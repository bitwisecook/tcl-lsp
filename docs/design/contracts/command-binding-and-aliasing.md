# Contract: command binding, aliasing & resolution

> The one resolution model all command-name indirection shares —
> `rename`, `interp alias`, `namespace import`/`export`/`forget`,
> `namespace path`, ensembles, and the `::tcl::mathop` / `::tcl::mathfunc`
> operator commands — and how an AOT compiler may snapshot it safely. The
> runtime mechanics are [runtime/rename-alias.md](../runtime/rename-alias.md),
> [runtime/namespace-tree.md](../runtime/namespace-tree.md), and
> [runtime/command-introspection.md](../runtime/command-introspection.md); the
> LSP-side alias tracking is
> [command-alias-resolution.md](command-alias-resolution.md). This is the
> command-layer parallel of
> [runtime-variable-frame-model.md](runtime-variable-frame-model.md).

## Why resolution is a runtime function

A command name does not name a fixed implementation. `rename` moves a binding,
`interp alias` adds a redirect with frozen prefix args, `namespace import`
installs a transparent redirect, an ensemble maps a subcommand to a target,
`namespace path` adds search fallback, and a plain `proc` can shadow a builtin
— all at runtime, often mid-eval. An AOT compiler that resolves `+` or `dict
for` or an aliased `=` *once* and bakes in the answer is correct only until any
of those mutate the binding. Resolution is a runtime function with a guarded
compile-time cache, never a compile-time fact.

**Design rule:** there is exactly one way to reach a command —
`resolve(ns, name) → target`, evaluated against the command tables *as they
are at the moment of the call*. Compile-time resolution
(`canonical_command`) is a snapshot of that function behind a binding-stability
guard; it is never a parallel source of truth.

## The resolution function (the contract)

`resolve(currentNs, name) → *Command | unknown`:

1. **Parse the name.** Leading or embedded `::` ⇒ *qualified* (absolute if
   leading `::`, else relative to `currentNs`); otherwise *unqualified*.
2. **Qualified `::a::b::cmd`:** resolve namespace `::a::b`, look up `cmd` in
   its command table directly. No path search, no import fallback.
3. **Unqualified `cmd`**, in order:
   1. `currentNs`'s command table,
   2. each namespace on `currentNs`'s **`namespace path`** (in declared
      order),
   3. the global namespace `::`,
   4. the **`unknown`** command (auto-load, ensemble-unknown, or the
      `invalid command name "cmd"` error).
4. **Follow the binding.** A resolved Command may itself be a *redirect*
   (`namespace import` → unwrap transparently to the terminal source) or an
   *alias* (`interp alias` → do **not** unwrap; the trampoline re-resolves the
   stored target by name on dispatch). An ensemble Command maps a *subcommand*
   to a further target (step 6).

Resolution is by table state at call time — never memoised across an eval,
trace, or sourced-file boundary.

## The binding forms

| Form | What it installs | Mutation trigger | Unwrapped by lookup? |
|---|---|---|---|
| `proc` / builtin | a terminal Command | redefinition shadows | — |
| `rename old new` | moves Command old→new; `new=""` deletes | rename/delete | — |
| `interp alias {} new {} tgt ?pre…?` | redirect to `tgt` with frozen prefix `pre` | create/delete; lazily sees `tgt` deletion | **No** (queryable) |
| `namespace import ns::pat` | `CMD_IMPORTED` redirect → source | source rename/delete, `namespace forget` | **Yes** (transparent) |
| `namespace export pat` | export *gate* only | re-export | n/a (creates nothing) |
| `namespace path {ns…}` | command search fallback | path change | n/a (pure search) |
| ensemble (`dict`, `string`, …) | subcommand→target map | `namespace ensemble configure -map` | n/a (maps, see *Ensembles*) |
| `::tcl::mathop::+` etc. | real operator commands | overridable like any command | — |

A `proc` whose name lies in a namespace that does not exist raises
`unknown namespace` and installs nothing (8.4 to 9.1); unlike `rename`,
`interp alias` and `namespace eval`, it never creates one. The may-binding
state therefore carries the namespaces known to exist on every path: the
interpreter's own (those holding a shipped builtin), plus each one a literal
`namespace eval` creates, or a `rename` to a qualified target once its source
is known to be bound. A join keeps only those on both sides, a region that may
be skipped or repeated keeps only those that existed on entry, and a deletion
removes the namespace and everything below it. A definition into any other
namespace only adds a possible binding, so a later call through it is never
an exact procedure call (#2424).

### rename
`rename old new` moves the Command between namespace command tables;
`rename old ""` deletes and must splice the command out of every importer's
redirect list and deactivate those redirects.

Self-rename is **not** a no-op: `TclRenameCommand` checks the destination's
hash table before it removes the source, so `rename foo foo` finds the source
itself occupying the slot and is refused like any other occupied destination —
`can't rename to "foo": command already exists`, errorcode `TCL OPERATION
RENAME TARGET_EXISTS`.

There is **no protected-command list**. `rename return myreturn` and `rename
error myerror` both succeed on tclsh 8.6.16 and 9.0.4, and the runtime allows
them (pinned by `cmd_alias.rs::tests::rename_builtin_return_is_allowed`).
What `rename` refuses is about the move, not the source: an occupied
destination (above), a rename that would close an alias cycle (`cannot define
or rename alias "X": would create a loop`), and a builtin the emulated release
does not carry. A missing source is `can't rename "X": command doesn't exist`,
or `can't delete "X": command doesn't exist` when the destination is empty —
the verb follows the requested operation. All three carry C's errorcodes
(`TCL LOOKUP COMMAND X` on a miss).

Renaming a command does **not** chase existing
`interp alias` targets — an alias stores the target *name*, so after a rename
the stored name simply stops resolving (matches C).

Static analysis keeps every load-level retirement of a name in source order
(`AnalysisResult::retired_commands`: `rename OLD …` for `OLD`, `rename OLD
{}`, and a destroying `interp alias {} NAME {}`). A top-level call is live
only when the name's establishing fact lies between the latest retirement
before the call and the call itself, so a call in the gap before a later
recreation is unresolved (W123). An absolute head (`::saved`, `::Sample`) is
judged the same way once a load-level retirement of that exact name precedes
the call; any other qualified head stays unknown. The rename/alias chase
(`analyser::indirection::walk`) stops at a slot emptied after its binding. An
alias, rename target or class is judged by its establishment in effect at the
call, not its last one. The workspace index retires a `rename`/alias link
after its own offset in the same document. A `rename` link records the command
its source denoted when it ran, so `rename helper saved; rename saved current`
still sends `current` to `helper` once `saved` retires. The index's cross-file
W123 settlement counts only other documents' definitions, because the analyser
has already placed the document's own at the call. Go-to-definition at such a
retired call answers none of the document's own declarations, whichever tier
asks (#973).

A call through a qualified import (`dst::p` after `namespace eval dst
{namespace import ::src::p}`) resolves in its own document through the import
edge live at the call, as a bare call inside `dst` does. A later `rename dst::p
…` retires the link for the workspace but not for the calls that ran before it.
A relative qualified call resolves this way only from `::` with no `namespace
path`, and only while no procedure, alias or nearer slot holds the name first;
anywhere else it is left to the ordinary resolvers. A slot along the chain,
the source included, ends the walk when the import that reached it captured an
alias there (one that no later procedure declaration or import into the slot
had replaced before the capture), or when an alias has since replaced the
captured command, either where it stands or where a static rename made after
the capture moved it, and no later procedure declaration or import there has
taken the slot back. The same holds for an alias on the call's own slot. Only
an alias that certainly ran counts: one inside a procedure that may never be
called replaces nothing. An import made after its source was deleted (and not
declared again) reaches nothing. A declaration replaces an alias only once it
is in effect at the call. An alias made into a slot the command had already left
fills an empty slot and does not, and a rename made before the capture moved
some other command (#3109).

A load-level `rename OLD NEW` whose `NEW` already names a command fails
(`can't rename to "NEW": command already exists`) and changes nothing: it
neither retires `OLD` nor binds `NEW`. Analysis proves the destination exists
when it is `OLD` itself, a procedure (not a class, whose destruction the walk
does not model) declared earlier in straight-line
code (outside any control-flow body, so `if {0} {proc b {} {}}` is no proof, and
not after another command of a `catch` body, which may have stopped it) and
still live, or a builtin that a fresh interpreter of the document's dialect
holds in its global command table (`dict` is not in Tcl 8.4's; nor is `my`,
`next` or a bare `tcl::mathop` operator in any) that nothing has retired.
No library procedure counts (an autoloaded one such as `parray`, or `timerate`
on Tcl 8.6, which `tclIndex` imports on first use; an application-defined
callback such as `bgerror`; or even `unknown`, since the registry does not
record which ones Tcl defines at startup), and no package's command does. Nor
does a spec marked `ABSENT_FROM_STOCK_INTERP`: `memory` (debug builds only),
`registry` (a Windows package), `http` (a package name), `filename` (a manual
page) and the regex-quote idiom names. A command from a later release than the
dialect's is not in its table either (`unload` arrived in 8.5) (#3199). Only a `NEW` in the global
namespace is judged, since any other namespace may have gone with a `namespace
delete` the walk does not model, and a relative `NEW` only from there. After an
`interp hide` in the main interpreter, or a `namespace import` into the global
namespace (a later `namespace forget` or `namespace delete` may free the name),
nothing is judged. Nor is a destination when an earlier word other than a
command head has `NEW` as its value (`interp create NEW`, `coroutine NEW`,
`oo::class create NEW`, an alias or import of it), or has a value the walk
cannot resolve, because the command made there may have replaced the
destination and then gone away. A script that is not a braced body or
expression the walk reads (`eval "rename b {}"`, `proc k {} $s`) is such a
word, and so is a string holding a command substitution. Every name in any
other string counts as named, since the string may later run as a script.
Code from outside the document ends the proof too: a `source`d file, or a call
to a command that neither the registry nor this document declares. Packages
loaded by `package require` are assumed not to delete global commands. A
self-rename is judged only once both names resolve from `::` (#3110).

The compiler's typed command-binding sites also track whether `source` or a
native extension initializer may execute code outside the analysed module
before the site runs. The positioned state carries this fact into later
procedure entries. A store whose original command may have been replaced
cannot be removed as a builtin assignment (#2953). A package load retains
its existing, more general command-domain opacity.

Workspace diagnostics may prove an initial absolute source against the exact
file bytes the host read. The proof models a project entry in a stock Tcl
interpreter. It requires a declaration-only library and checks the entry
script and every declared body for calls that preserve the binding table.
An unread library, a relative source path, or a known workspace caller
that may supply an inherited interpreter state keeps the typed sites
conservative. Single-file optimisation does not supply workspace evidence.

### interp alias
The alias trampoline re-resolves the stored target **by name on every
dispatch, anchored at the global namespace**, and prepends the frozen prefix
args. It therefore lazily observes target *deletion* (the alias then errors)
but does **not** follow target *rename*. Aliases are **not** unwrapped by
lookup (so `interp alias {} new` can introspect the redirect), whereas imports
**are**. Chains (`a→b`, `b→expr`) are literal and resolved per call — never
pre-flattened.

### coroutine and interp create

`coroutine NAME …` and `interp create NAME` bind NAME as `proc` does: a builtin
or a procedure of that name is replaced (tclsh 8.6 to 9.1, and 8.4 on for
`interp create`), and it does not come back when the coroutine ends. The
registry states both as a `CommandBindingTransition::Define` of kind
`Command`, so no call of NAME is trusted as what it was (#3262). A computed
NAME may be any command, as for `rename $a b`. A child's path of several
elements, `interp create {kid sub}`, names a command of `kid`.

### namespace import / export / forget
`export` only *gates* what `import` may pull; it installs nothing. `import`
installs a transparent `CMD_IMPORTED` redirect that lookups unwrap to the
terminal source; it is a **snapshot** of matching exported commands at import
time (commands added to the source later are not retroactively imported).
Renaming/deleting the source, or `namespace forget`, splices the redirect out.

### namespace path & ::tcl::mathop / ::tcl::mathfunc
`namespace path` is pure search fallback (step 3.2), not a redirect. The
operator commands live in `::tcl::mathop` and math functions in
`::tcl::mathfunc`; as *commands* they are reachable only by qualification or
by putting `::tcl::mathop` on the path (`namespace path ::tcl::mathop; + 1 2`).

**Do not conflate `expr`'s internal dispatch with the command path.**
`expr {1+2}` does not consult the command table; `+ 1 2` (as a command) does.
But `::tcl::mathfunc::foo` *is* overridable and `expr`'s function-call path
resolves it through the command table — model that single hook, not two.

## Ensembles

An ensemble command maps `ens sub …` → a target: default `::ens::sub`, or via
`-map`. The subcommand is resolved by unambiguous prefix-abbreviation unless
`-prefix 0`; `-subcommands` restricts the set; `-unknown` handles misses.
Treat ensemble subcommand dispatch as a **resolution step declared in the
registry**, so `string cat`, `dict get`, `info exists` resolve uniformly. The
two runtimes install `::dict` as a configurable ensemble on Tcl 8.5 and
later. Its initial map comes from the registry's subcommands for the active
release and points to the `::tcl::dict::*` implementations. The TclVM
compiled `dict for` and `dict map` paths check the live ensemble and target
before using the built-in loop. A configured target otherwise runs through
ordinary ensemble dispatch. The same check keeps intrinsic guards tied to
the shipped map and its live backing commands.

An ensemble reads its table when it is **called**, so static analysis settles
an ensemble call where the call runs, not where the walk meets it
(`tcl_compiler::analyser::ensemble_dispatch`, #2992). The analyser logs each
`namespace ensemble create|configure` and settles the document's calls once
the walk is over. A proc body therefore sees an ensemble created below it, a
load-level call sees only what is above it, and a `namespace export -clear` in
a proc that may never run removes nothing. The head goes through ordinary
command resolution first, so `tool work` inside `::tool` reaches the ensemble
`::tool` unless `::tool::tool` exists. A call whose head no definition in its
document explains is published as an `OpenEnsembleDispatch`; the workspace
index settles it with the same `DispatchTable` against the ensembles, exports
and procs of every document. Where no `source` or `package require` orders two
documents, the other one's load-level commands count as run.

## AOT compiler implications — the binding lattice

`canonical_command` is a **lowering-time snapshot** of `resolve` (alias /
import / qualified spelling / ensemble rewrite collapsed to `::ns::cmd`). It is
sound only while the binding cannot have changed by call time. The
stability assumption is violated by `rename`, `interp alias` create/delete,
`namespace import`/`forget`, a `namespace path` change, and `proc`
redefinition.

* **Binding lattice (the guard).** Track a binding state per command name so
  only an unperturbed binding may take an inline fast path; any rebinding op
  demotes the name and forces dispatch through the live runtime command
  table. `tcl_compiler::command_binding` implements this in two layers:
  * **Flow-sensitive**, within one CFG — `CommandBinding` runs a forward
    dataflow whose per-name lattice is `BindingKind`: `Bottom` (⊥) →
    `Builtin` / `Proc` / `Command` / `Class` / `Alias` → `Opaque`
    (renamed-away, deleted, or never defined, so it dispatches to `unknown`)
    → `Unknown` (⊤: conflicting bindings at a merge, or a dynamic mutation).
    A `Binding` carries the kind plus a target qname for `Proc`, `Class`, and
    `Alias`.
  * **Flow-insensitive and whole-module** — `ModuleCommandMutations` is the
    fold-and-specialisation gate for the optimiser **and for codegen**
    (issue #1585). C Tcl reaches the same answer dynamically: it
    inline-compiles a builtin unconditionally but wraps every command in
    `INST_START_CMD`, which re-dispatches the slow way once
    `iPtr->compileEpoch` moves (`tclExecute.c`, `instStartCmdFailed`). This
    compiler emits no epoch guard, so `codegen_module` scans the unit once
    and `CodegenCtx::trusts_builtin` gates the `list` / `format` /
    `dict create` text folds and the registry-driven inline emitters —
    the concrete form of the "barriers for the unresolvable" rule below. A `rename` / redefinition / `interp alias` buried
    in a proc body only fires when that proc is called, and cross-proc call
    order is not statically known, so any builtin some body may rebind is
    untrusted *everywhere*. `trusts(name)` gates folding a builtin with its
    original semantics; `trusts_proc_binding(name)` gates the O103 proc-call
    constant fold and is deliberately **not** restricted to builtins — a
    plain `proc NAME { … }` declaration is excluded (declaring a name as
    itself is trustworthy), only `rename` / `interp alias` touching the name
    demotes it. A rebinding of an ensemble's implementation command, such as
    `proc ::tcl::dict::size` or `proc ::tcl::string::length`, untrusts the
    ensemble too (`CommandRegistry::ensemble_implemented_by`), because the
    core ensembles run that command for the subcommand (#2423). A nested
    ensemble maps to its top-level command: `proc
    ::tcl::binary::encode::base64` untrusts `binary`, and
    `proc ::oo::InfoObject::isa` untrusts `info`. The registry seeds these
    implementation namespaces and `interpreter_namespaces` from one
    namespace topology, so every namespace an ensemble dispatches into also
    exists before a script runs (on the releases where tclsh has it). A dynamic
    (statically unknown target) rebinding anywhere sets
    `dynamic`, which makes both queries answer `false` for every name; a
    computed command word is one, whether it heads a statement (`$cmd …`,
    `{*}$cmd`, `$obj method`) or a substitution (`[$cmd]`), since it may
    name `rename` (#2218). A statement's word that ends in a literal
    `::name` (`${ns}::setdef`) names only a command with that tail and is
    resolved as before, which the constant head fold relies on, unless the
    builtin `::name` called with the statement's arguments may change a
    binding: `${ns}::rename ::expr ::realexpr` is `::rename` where `ns` is
    empty, so it counts as computed. Such a word can still reach an unknown
    `X::name` through the unknown handler, a gap the literal spelling
    `tc::nosuch` does not have.
    `distrust_all()` is the sound stand-in for a consumer with no
    whole-module view at all, and `CommandTrustSnapshot` is the canonical
    hashable form so the fact can ride inside a memoisation key.
  * **Frame opacity is scoped, name opacity is not.** A body that runs in a
    namespace chosen at run time — a `TclOO` method, whose receiver namespace
    is not known until dispatch — and that names any command relatively can
    reach an implementation this module does not contain. That is a fact
    about the *frame*: `has_runtime_selected_frames()` reports it, and a
    consumer folding **inside** such a body (the O129 `TclOO` frame constant)
    must abstain on it, because a receiver-local command can shadow any head
    the body names. It is deliberately **not** folded into `dynamic`: a
    receiver namespace cannot change what a name resolves to in a namespace
    this scan *can* spell, so the top level and every procedure keep their
    folds. What does carry past the frame is a binding *change* made from it
    — its subject resolves where the scan cannot look — and that sets
    `dynamic` in the ordinary way. Widening on the frame alone would let one
    unremarkable method (`method greet {} { puts hi }`) distrust every name in
    the compilation unit.
* **Keep both spellings.** Match optimiser/registry patterns on
  the *canonical* form, but retain the *source* spelling for the eval-fallback:
  the user's bare name resolves through the live scope walk (a namespace-local
  proc), whereas an eagerly-globalised `::name` would miss it.
* **Invalidate coarsely.** Resolution caches (proc LRU, path-resolution,
  ensemble maps) must be epoch-invalidated on every rebinding op.
  Coarse-but-correct (wipe the LRU on any rename) beats a clever partial
  invalidation.
* **Barriers for the unresolvable.** When a call's binding can't be proven
  stable, lower it to an interpreter barrier (a real invoke), not an inlined
  builtin — the same discipline the qualified-`foreach` fallback needs (see
  [compiled-scope-and-name-lowering.md](compiled-scope-and-name-lowering.md)).

### Who a command head is: one resolver

Every driver asks one question of a command head: who is it here? The answer
is `crate::realm::HeadVerdict`, produced by
`ModuleCommandBindings::resolve_head` from a `HeadSpelling` (literal, a
substituted word ending in a literal `::name`, or computed). Each variant has
one answer to the two questions consumers ask: `trusted()` (may a fold apply
the registry builtin's semantics?) and `is_unseen()` (may the call run code
nobody can see?).

| Variant | Meaning | `trusted()` | `is_unseen()` |
|---|---|---|---|
| `Builtin(key)` | one registry target, no prepended argument, unperturbed | yes | no |
| `EnsembleImplementation { key, ensemble, tail }` | the command a builtin ensemble runs for a subcommand (`::tcl::string::length`, nested `::tcl::binary::encode::base64`) | yes | no |
| `UserProc(key)` | exactly one procedure of the module | no | no |
| `Stubbed(key)` | a command the document declares (`# tcl-lsp: stub`) | no | no |
| `Rebound { key, resolvable: true }` | every target is nameable but the binding may have moved, or opacity elsewhere withdraws trust | no | no |
| `Rebound { key, resolvable: false }` | a target nobody can name, or any head once a rebinding moved an unnameable subject | no | yes |
| `Unknown` | a relative head in a runtime-selected frame, or a spelling nothing binds (the unknown handler runs) | no | yes |
| `Computed` | a substituted head that may name any command, `rename` included | no | yes |

A command that transitions bindings (`proc`, `rename`, `interp alias`) takes
effect unless its own head could be something else: an unnameable rebinding
ran, or this spelling's own binding is unknown. Module-wide opacity alone, as
after a package load or a glob import, withdraws trust but not the transition,
so a literal `proc Make` after `package require tcltest` defines `::Make`, and
a later `Make new` is `Rebound { resolvable: true }`, a seen call (#2914).

The realm keeps one command table per namespace, keyed by the namespace's
fully-qualified name. A `proc`, `rename` target or alias is recorded in the
table its name selects: a qualified `proc ::n::format` writes `::n`'s table
wherever it is declared, a relative `a::b` resolves against the declaring
namespace, and a `namespace eval` that implicitly creates a parent (`::n` for
`::n::inner`) opens that parent's table too. An unqualified
`interp alias {} name …` installs `name` in the global table even inside
`namespace eval` (`Tcl_CreateObjCommand` in `TclAliasCreate`). An unqualified
head looks in the current namespace's table before the global one, so a later
deletion of the local slot restores the global fallback (#2065).

A literal `namespace import` installs each matching exported command into the
importing namespace's table. The candidates are the registry's exported
commands and the document's own commands whose names match the source
namespace's `namespace export` patterns at the time of the import. An imported
document command takes the identity its source has: the registry command a
proven alias or import chain names, or a takeover of the name it lands on.
Without `-force`, an import that would replace a defined command or a builtin
in the destination installs nothing, and neither do the patterns after it, as
in `Tcl_Import`. An export pattern the scan cannot read leaves the namespace's
exports unknown, so a later import from it states nothing. `namespace delete`
deletes every command in the deleted tree, and every import of one of them
into another namespace. An import runs the command it was made from wherever a
later `rename` moves that command, so deleting or forgetting the old source
namespace leaves the import, and `namespace forget` of the new location
removes it. Deleting that command (`rename SOURCE {}`) deletes every import
of it, including one a `rename` has moved to another name. A `proc` or an
alias that rebinds that command in place keeps its imports, which then run the
new command, and so does a `namespace import -force` that replaces it. A later `namespace eval` of the same name starts with
an empty table, so bare heads fall back to the global table (#3070).

Hover and go-to-definition follow a `rename` whose destination a call reaches
through its namespace (`fmt2` in `::n` after `rename ::n::format ::n::fmt2`).
Hover shows the procedure under the name the call reaches, and definition
returns the declaration the call runs. As in Tcl's lookup, the first
candidate name that holds a procedure, a live import or a builtin the
document has not destroyed decides, so an import
into the call's namespace wins over a global rename destination. Neither
resolves after a later load-level deletion, procedure declaration or forced
import of the destination.

The builtins that depend on a rebound implementation command (the ensemble
of `proc ::tcl::dict::size`) are a projection's concern, `untrusted_names_for`,
not the head's own identity.

#### Inventory: every site that classified a head or decided trust

The sites below were found when the resolver was introduced (S16). The last
column says which variant or query each one maps to; a site is migrated when
it reads the resolver instead of its own test.

| Site | Input | Verdict | Maps to |
|---|---|---|---|
| `command_binding::statement_head_is_computed`, `literal_command_tail` (#2864) | statement's head `WordExpr`, args | computed bool; a literal `::name` tail is exempt unless that command may rebind | `HeadSpelling::of_statement` |
| `collect_binding_states` statement walk | `ExecutionNamespace::for_head(command)` | `None` widens resolution only | `Unknown` |
| `apply_embedded_command_transition` | `CommandWord` head | not literal: computed; namespace unknown: opaque binding mutation | `Computed` / `Unknown` |
| `ModuleCommandBindings::advance_source_order_for_command` | `CommandWord` head | the same rule, a third copy | `Computed` / `Unknown` |
| `command_binding_site_target` | typed-lowering `CommandBindingSite` | `TheBuiltin` / `UserProcedure` / `Unknown` | `Builtin`/`Stubbed`/`EnsembleImplementation` matching the site's identity, `UserProc`, the rest |
| `ModuleCommandBindings::resolved_embedded_head` | head, namespace | one registry target with its prepended words | `trusted()` heads, or `Rebound { resolvable: true }` through an alias |
| `mutation_projection`, `collect_tampered_builtins`, `untrusted_names_for` (#2870) | changed key, its default kind | untrusted builtin names: itself, a qualified shadow's tail, the ensemble it implements | projection over `Builtin` / `EnsembleImplementation` |
| `ModuleCommandMutations::with_document_declarations` (#2883) | `DocumentCommandSurface` | a declared builtin is untrusted | `Stubbed` |
| `irules_checks` copy-propagation gate | `ModuleCommandMutations::document_verdict` (migrated) | verdict | `trusted()`; a declared builtin is `Stubbed` |
| `ModuleCommandMutations::trusts` / `observed_binding_is_the_builtin` | builtin name | bool | `trusted()` under the whole-module / observed-bindings stance |
| `value_transfer::LatticeDriver::trusted` (#2883) | head, `FoldTrust` | bool | the same, one stance each |
| `taint::NestedHeads::resolve`, `CommandHeadContext::identities_of` (#2812, #2858) | head, offset, shadowed-proc test, `CommandBindingRealm` | registry name or none | `Builtin` or `Rebound` / `UserProc` |
| `realm::CommandBindingRealm::resolve` / `binding_at` / `knowledge_at` | head, byte offset | `Command(name)` / `Rebound`; `Must` / `Absent` / `Unknown` | `Builtin`, `Rebound`, `Unknown` (deleted) |
| `cfg_builder::call_is_unseen`, `head_is_unseen`, `command_reaches_unseen`, `statement_has_literal_head` | head, bindings before the call, args | unseen bool | `is_unseen()`, plus the argument-dependent alias-to-code and sourced-file tests |
| `unwritten_instance_vars::statement_head_is_computed` (#2607) | first argv token kind `Var`/`Cmd` | computed bool | `HeadSpelling::Computed` |
| `interprocedural::transfer` `callee`, taint head collection | `HeadSpelling::of_text` (migrated) | spelling | `HeadSpelling::Computed` |
| `tcl-registry` `NamespaceTopology`, `ensemble_implemented_by`, `interpreter_namespaces` (#2867, #2870) | registry specs, `PRIVATE_TCL_NAMESPACES`, `NESTED_CORE_ENSEMBLES` | existing namespaces; implementation namespace to ensemble | the seed `EnsembleImplementation` reads |
| `realm::qualified_namespace`, `command_binding::qualified_namespace`, `qualify_execution_name`, `join_ns` | enclosing namespace, written word | a qualified name | one qualification owner |

Where each site stands:

- **Read the resolver:**
  - the statement walk (`HeadSpelling::of_statement`);
  - the embedded walk and source-order replay (`HeadSpelling::of_command_word`
    plus `ModuleCommandBindings::recovered_head`);
  - typed-lowering sites (`resolve_head`);
  - taint's nested heads (`CommandBindingRealm::verdict_at`);
  - fold trust (`ModuleCommandMutations::builtin_verdict`, which `trusts`,
    `observed_binding_is_the_builtin` and `LatticeDriver::trusted` answer
    through).
- **Already shared:** the binding projections share `untrusted_names_for`, and
  the registry seeds share `NamespaceTopology`.
- **One rule:** namespace qualification is `realm::qualify_namespace`.
- **CFG unseen heads:** `cfg_builder::head_is_unseen` takes a head as unseen
  whenever `resolve_head` answers `is_unseen()`. Its only own question is
  whether a registry target reached through an alias or rename runs code,
  which a verdict does not carry.
- **Stub and text spellings:** the `irules_checks` copy gate reads
  `ModuleCommandMutations::document_verdict`; `interprocedural::transfer` and
  taint's head collection read `HeadSpelling::of_text`.
- **Rebound builtins:** `interprocedural::transfer`'s callee test and
  `typed_heads_stand` read `builtin_verdict(.., ObservedBindings).trusted()`;
  `rebinds_builtin` is deleted.
- **Computed heads:** `unwritten_instance_vars` reads
  `HeadSpelling::of_statement`; its own `statement_head_is_computed` is
  deleted.

The last three were merged with the behaviour changes `DISAGREEMENTS.md` D4
and D5 describe.

### Running bytecode across a rebinding, per release

From 8.5 every compiled command starts with `INST_START_CMD`, so a rebinding
reaches running bytecode at the next command: tclvm replays that command from
source. Tcl 8.4 checks its compile epoch only when bytecode is entered
(`TclCompEvalObj`), so a running unit keeps the commands it compiled until its
next entry. `TclVersion::revalidates_running_bytecode` separates the two, and
the 8.4 behaviour is carried by explicit facts rather than inferred at run
time:

* **What 8.4 compiles** — `tcl_registry::release_compilation`. The
  `builtInCmds` entries with a `compileProc`, each with the word shapes its
  `compileProc` declines (`tclCompCmds.c`): `append` with more than two
  arguments, `lappend` with other than two, `lindex` with none, `lset` with
  fewer than two, `regexp` with options other than `-nocase`/`--`, a
  non-plain pattern or match variables, `string` subcommands other than the
  compiled ones or with the wrong word count, and `catch`/`foreach` variables
  that are not local scalars. Those that decline outside a procedure body
  (`foreach`, `lappend`, `list`, `return`, `catch` with a result variable),
  and those that need literal words (`if`, `for`, `while`, `foreach`). A
  `return` of at most one word compiles only outside a catch range
  (`ReleaseBinding::CompiledInProcedureOutsideCatch`). A `compileProc` that
  reports a wrong-arity error counts as compiled. An invocation's
  `InvocationShape` (its words, literal or not) rides on its
  `CommandBindingSite` and on each codegen requirement. `eval` and `uplevel`
  scripts are evaluated directly (`TCL_EVAL_DIRECT`), as is a `source`d file
  (`Tcl_EvalEx`).
* **Which script bodies exist** — `cfg::Function::body_scripts`: each body a
  structured command evaluates (loop bodies, `for` steps, `if`/`switch` arms,
  `catch` bodies, an inline `eval` block), with its owner and blocks.
* **Per-instruction metadata** (8.4 only; out-of-band, so the disassembly is
  unchanged): `release_binding` on a literal-headed invoke, `release_hold` on
  a command boundary (whether 8.4 compiled every command the boundary's
  specialised instructions rely on), `release_body` / `release_body_entry`
  for the body tree, and `script_command` on the first instruction of each
  command of a directly evaluated script, which names the command an error
  that reaches level 0 logs.
* **The VM** (`tcl_vm::release_units`) decides, when it enters a body, whether
  the body runs in the enclosing unit or in a fresh one. That depends on the
  enclosing unit's `UnitKind`: whether it is a procedure body and whether it
  runs inside a catch range, which only the running activation knows. A
  stale boundary whose hold binds in a unit entered before the change keeps
  running instead of replaying. A compiled invocation runs the builtin its
  name resolved to when the unit was entered, if a later change removed or
  replaced it: the interpreter keeps a `CommandTableHistory` of each change
  to a name 8.4 may compile, with what the name held before it, and resolves
  the name as 8.4 does (`ns::name`, then `name`) against that history. A
  body the VM runs through an invoked builtin that 8.4 compiles inherits the
  invoking unit, and a `catch` activation marks the inherited unit as inside
  a catch range.
* **Reference bodies** — under a release that does not revalidate running
  bytecode, spec-pack reference bodies are not inlined: 8.4 would run them as
  procedures, each its own unit.

### Calls to code the module cannot see

A head the module can name brings its frame effect from the registry (a
builtin's declared traits and variable roles), from the summary of a
procedure the module defines, or from the document's declaration of a plain
call — a stub that states its frame effect and nothing else the flow graph
would have to read from it (`Module::declared_frame_effects`, see
[dialect-stubs.md](dialect-stubs.md#frame-effect)), which the fresh
interpreter's command table binds beside the registry's names. A head it
cannot name may reach the frame it is called from — an autoloaded or
unknown-handled callee runs `upvar 1` or `uplevel 1` there on every release —
so the call widens the names that frame holds, once. The binding lattice
decides which heads those are, at the call site and in Tcl's evaluation order:
a spelling neither the registry ships for the dialect, nor the document
declares as a plain call, nor the module binds, which Tcl dispatches to the
unresolved-command handler; a binding the source-order timeline cannot name,
after a `rename` or an alias of a computed name, or any spelling once a
transition moved a name the timeline cannot name; a registry command the head
reaches through another binding — an alias, a rename, the unresolved-command
handler — whose traits include `EVALUATES_CODE`, `CREATES_BARRIER` or
`CREATES_DYNAMIC_BARRIER`, since the flow graph lowers no code reached that
way; and a computed head. The projection follows terminal alias resolution and
applies the same rule to direct and embedded invocations; it does not identify
handlers by command spelling. The CFG represents the widening with one
non-dispatching statement, `SyntheticMarker::UnseenCall`, beside the call (or
ahead of a host statement whose command substitution makes it), so codegen
does not invoke the handler twice.

The registry's `AUTOLOADED_LIBRARY_PROC` trait marks library commands that
can start absent. If the binding lattice sees a replacement fallback handler,
it includes the handler as a possible target with the written command name
prepended to its arguments. The registry implementation remains possible for
an already loaded command and represents the default handler's autoload path.

The historical may-binding state remains a module-wide union for reachability;
it therefore retains a registry fallback alongside a source-defined procedure.
Consumers that need execution-point facts use the separate source binding
timeline: it records each statement before substitutions and before its direct
call, in Tcl's substitution-before-direct order, and joins conditional and
loop paths conservatively.  Procedure CFGs start from the timeline suffix
reachable after their definition together with closed-root boundary state, so
pre-definition fallbacks do not taint later procedures while later unknown
rebinding still does.  The marker is analysis-only and never dispatches or adds
an executable command/frame/SSA/memory effect. SCCP assigns fresh overdefined
value versions to the names live after it, including version-0 parameter
seeds: the code it reaches can change a caller parameter through `upvar`
without a source assignment. Ordinary barriers retain the existing
parameter-seed policy. Only the argument-sensitive rerun of an
interprocedurally proven pure procedure retains its immutable caller-bound
seeds. Backward liveness determines the affected names; fresh versions
preserve earlier proofs even for a value used on both sides. The value-clobber
sidecar records prior/fresh pairs separately from executable writes. Binding
and provenance consumers follow the prior version: a possible value mutation
does not establish a definite source assignment or erase existing taint and
byte-array provenance. Undefined-variable analysis retains unset and
after-loop binding evidence through the same lineage. The SSA also records the
version each name holds where the marker stands: the code may read it, so a
store to it is never dead.

## Hazards to design in (not patch)

* **Re-entrancy.** An alias / rename / import may be created mid-eval (inside a
  trace, an ensemble `-unknown`, or a sourced file). Resolution must always be
  against current table state.
* **Cycles & chains.** `alias→alias`, import-of-import, `rename a b; rename b
  a`. Resolve by-name per call (lazy) so creation can't loop; detect
  self-cycles where C does.
* **Aliasing ≍ traces.** This is the command-layer parallel of variable traces
  ([variable-trace-dispatch-and-introspection.md](variable-trace-dispatch-and-introspection.md)):
  both are re-entrant, both invalidate compile-time assumptions, both must
  funnel through one resolver/dispatcher.

## Contract vs. incompatible-by-design

| Behaviour | Class | Notes |
|---|---|---|
| Unqualified resolution order: current ns → path → global → unknown | **Contract** | Path makes bare `+` resolve via `::tcl::mathop`. |
| `rename` move/delete, importer splice, occupied-destination refusal | **Contract** | `can't rename "X": …` / `can't delete "X": …` / `can't rename to "X": command already exists` verbatim. No protected-builtin list — `rename return myreturn` succeeds. |
| `interp alias` frozen prefix, by-name target re-resolve, no rename-follow | **Contract** | Lazily sees target deletion only. |
| `import` transparent unwrap; snapshot-at-import; `forget`/source-rename splice | **Contract** | Imports unwrapped, aliases not. |
| Ensemble subcommand prefix-match, `-map`/`-unknown`/`-subcommands` | **Contract** | `dict for`→`::tcl::dict::for` rewrite. |
| `::tcl::mathfunc::X` overrides seen by `expr`; `::tcl::mathop` as commands | **Contract** | Don't conflate with `expr`'s internal op dispatch. |
| Error strings (`invalid command name`, `can't import …`, ambiguous subcmd) | **Contract** | Tested verbatim. |
| Internal Command struct layout, redirect-list pointers, LRU contents | **Incompatible-by-design** | Object-rep / refcount probes never match. |
| Which calls C bytecode-compiles vs invokes | **Internal** | Mirror the observable dispatch result, not C's codegen choice. |

## See also

- [runtime-variable-frame-model.md](runtime-variable-frame-model.md) — the
  variable-layer parallel (cell/frame indirection, aliasing, re-entrancy).
- [compiled-scope-and-name-lowering.md](compiled-scope-and-name-lowering.md) —
  the binding lattice's sibling for *variable* scope and barrier lowering.
- [command-resolution.md](command-resolution.md) — the conformance-gated
  resolution algorithm this contract's `resolve` is the runtime view of.
- [runtime/rename-alias.md](../runtime/rename-alias.md),
  [runtime/namespace-tree.md](../runtime/namespace-tree.md),
  [runtime/command-introspection.md](../runtime/command-introspection.md) —
  runtime dispatch, redirect lists, and the rename sidecar.
- [command-alias-resolution.md](command-alias-resolution.md) — LSP/analyser
  `interp alias` tracking (the static, editor-facing slice).

The marker for code the module cannot see allocates fresh SSA versions for
values live after the call. The versions live in `SsaFunction::value_clobbers`,
separately from executable statement writes, caller edges and frame evidence.
SCCP marks the fresh versions overdefined and preserves the reaching versions
for uses before the call. Explicit outputs of the invocation already have
fresh versions and keep their binding evidence. Preliminary SSA supplies
name-level liveness; the final rename walk places clobber joins through
ordinary phis.
Brace-quoted expression substitutions use the canonical owner's complete
command view for the same registry projection as ordinary substitutions. The
owner records one evaluation-ordered index stream across the ordinary and
in-frame expression inventories. Binding transitions and the unseen-code question replay
that stream; an earlier expression's nested renames reach both later siblings
and following statements without changing the inventories used by call graphs.
Both consumers use the same resolved registry head and alias-prepended argument
offsets when discovering expression words, so aliases preserve that ordering.
Role discovery uses the binding state before that substitution, so a later
alias redefinition does not hide an earlier expression's nested effects.
The owner replays each recovered invocation before discovering the next head's
expression roles. An alias created by an earlier substitution therefore enables
descent into a later sibling's expression without precomputing a stale inventory.

Conditional expression substitutions retain both executed and skipped binding
states. The shared expression AST owner identifies short-circuit and ternary
paths; replay joins the incoming state after each possibly executed command,
so a skipped alias replacement cannot erase an earlier evaluation target.

Global-frame script boundaries and calls to code the module cannot see are
independent effects. When one statement reaches both, CFG construction retains
both typed markers in ordinary substitutions, conditions, control inputs and
direct calls; the global boundary cannot replace the value clobber for seeded
parameters.

Compilation supplies the known entry bindings to SSA value clobber placement.
An unbound local version zero has no prior value to invalidate; parameter
seeds still receive fresh versions, while the first real local store retains
its executable definition identity. Raw CFG-only callers remain conservative
when entry-binding facts are unavailable.

Catch header substitutions materialise their effects before either inline or
opaque dispatch. Clobbered type reads widen rather than follow the
binding domain's executable lineage; subsequent collection writes retain the
unknown prior elements. Empty source-class factories retain collection type
precision only under the straight-line, registry-described proof documented
in the shared owner contract.
