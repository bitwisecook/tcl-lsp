# TclOO implementation

## Summary

The TclOO subsystem provides class hierarchy analysis for the LSP and runtime
execution in both the bytecode VM and standalone runtime. It covers
`oo::class create`, `oo::define`,
`oo::objdefine`, constructors, destructors, methods, mixins, filters, private
variables/methods (TIP 500), properties (TIP 558), and configurable support.

## Architecture

### Registry-driven definer grammar (`tcl-registry`)

Per `AGENTS.md`, member **recognition** and **argument layout** come entirely
from the definer's `definition_body` grammar (`tcl-registry/src/definer.rs`):
member sub-keywords (`method`, `constructor`, `variable`, …) with their
body / param / var layout (`MemberKind::Flat`), nested-member wrappers
(`self`, itcl's access modifiers — `MemberKind::Wrapper`), and flag-keyed
forms (`property` — `MemberKind::FlagKeyed`).  TclOO, snit, and [incr Tcl]
are pure registry data; the shared walkers hold no member-keyword lists.

What each member *declares* is registry data as well: `MemberSpec::effect`,
a family-neutral `MemberEffect` — `Callable` (receiver, `CallableRole`, and
the name / parameter-list / body slots) for `method`, `classmethod`,
`constructor`, `destructor`, snit's `typemethod` / `onconfigure` / `oncget`,
itcl's `proc`, and snit's `proc` (role `Procedure`: a procedure in the
type's namespace, reached by name and never dispatched); `Forward` for
`forward`; `StateDeclaration` for
`variable`, `typevariable`, `component`, `common` and snit's `option`;
`Relation` for `superclass`, `mixin`, `filter` and itcl's `inherit`;
`Visibility` for `export` / `unexport`; `Retraction` for `deletemethod` /
`renamemethod`; `InitScript` for `initialise` and snit's `typeconstructor`;
and `Configuration` for the wrappers, `definitionnamespace`, `property`,
`delegate` and `expose`.  A wrapper's effect on what it wraps is
`MemberSpec::wrapper_shift` — `self` moves the member to the class object,
`private` (and itcl's `public` / `protected` / `private`) declares its
visibility.  `DefinitionBodyGrammar::member_row` reads one member statement
into a `MemberRow` — the effect, the receiver after every wrapper, the
literal name, the `MemberArity` of a literal parameter list, the visibility
(option word, then wrapper, then the family's name rule), the body operand
and a slot's operation — so a consumer routes a member by what it declares,
never by its keyword.

The list-valued definition words — `filter`, `superclass`, `mixin`,
`variable` — are **slots** (`oo::Slot` instances in real Tcl), not
assignments, and their behaviour is registry data too
(`MemberSpec::slot`, a `SlotSpec`): each slot carries its
C-pinned default operation (`-append` for `filter`/`variable`, `-set` for
`superclass`/`mixin` — identical in 8.6.16 and 9.0.4) plus a dedup rule
(`variable` dedups, `filter` keeps duplicates), and the explicit
`-set` / `-append` / `-appendifnew` / `-prepend` / `-remove` / `-clear`
operations fold through the single `SlotSpec::apply` fold.  Every consumer
(the instance `filters`, the class-object `class_filters`, `superclasses`,
`mixins`, and declared `variables`) takes the identical fold, so `filter a;
filter b` keeps both live and `superclass -append B` extends rather than
being dropped as a flag.  Known limit: an unrecognised leading `-op` word
aborts the whole definition in real Tcl; the fold conservatively leaves the
slot unchanged rather than modelling the abort.

### Member arguments that name commands (`record_member_command_references`)

Definition calls resolve a unique prefix in the selected TclOO namespace
before reading the member's registry roles and word counts. The class and
object namespaces differ, so `oo::define C class` reaches `classmethod` in
Tcl 9.0 when supplied an inline tail, while `oo::objdefine o class C`
reaches the exact object-side `class` command. An ambiguous word follows
Tcl's ordinary fallback for that call form. Exact commands in the definition
namespace take precedence over member prefixes. A definition script also
looks for an exact global command before trying a prefix. Inline members use
the same count check whether the definer is a statement or runs in a
substitution.

A member argument that *names a command* is a first-class command reference,
recorded during the class-body walk so navigation reaches it exactly as a
direct call does.  Which arguments name commands is registry data, never a
member keyword the walker knows by name:

- `MemberSpec::all_args_ref == Some(MemberRefKind::Class)` — every argument is
  a class (`superclass A B`, `mixin ?-append? M …`, `[incr Tcl]`'s
  `inherit Base`).  A class is a command in `TclOO`, so each resolves in the
  referencing class's namespace (the one-hop call-site rule) and is recorded as
  a `command_invocation`.
- an `ArgRole::CommandName` position — one argument names a command
  (`forward NAME TARGET …`: the delegated command).

The recorder (`analyser/oo.rs::record_member_command_references`) unwraps a
`MemberKind::Wrapper` prefix (`self mixin …`) and skips flags (`-append`) and
dynamic names (`superclass $base`).  Because these references land in the same
`command_invocations` collection as ordinary calls, find-references, rename,
go-to-definition, and call-hierarchy resolve them across files through the
workspace index — and rename and references can never disagree about a
`superclass` / `mixin` / `inherit` site.

### Callback prefixes that name a method (`references.rs`)

A method reached through a callback prefix — `after 0 [list [self] tick]`,
`fileevent $s readable [namespace code [list my read]]`, `socket -server
[namespace code [list my connect]] $port` — is a method reference, and the four
navigation providers resolve it through one owner
(`tcl_lsp_core::references::callback_targets_from_command`). Recognition is
registry data throughout: the *slot* is an `ArgRole::Body` or
`ArgRole::CommandPrefix` position, the *builder* carries
`BUILDS_COMMAND_PREFIX` (`list`), and the *wrapper* carries
`WRAPS_COMMAND_PREFIX` (`namespace code`). No consumer names a command.

Three conditions bound it, and each abstains rather than guessing:

- **A sole substitution.** A compound outer word changes the prefix after the
  substitution runs — `[list [self] tick]Suffix` invokes `tickSuffix` — so only
  a whole-word `[…]` is an exact representation of the built command.
- **Not `{*}`-expanded, at any level.** `{*}` splices the value into the
  argument list, so the registry's role indices no longer describe where
  anything landed: `lsort -command {*}[list [self] compare] $items` runs the
  *object command* as the comparator and passes `compare` as an ordinary
  argument. Reading the word as if it were the callback slot invents a
  reference — and rename would rewrite it. One expansion invalidates every
  *later* index too, not just its own word, so the check is "every word up to
  this one is written out", and it is applied at the consumer's callback slot,
  inside the built prefix, and again at each `WRAPS_COMMAND_PREFIX` hop:
  `after idle [namespace code {*}[list my tick]]` gives `namespace code` two
  arguments and errors rather than dispatching anything. The compiler's prefix
  scan and the navigation scan both apply it.
- **One unambiguous same-scope constant**, for a prefix stored in a variable
  first (`set cb [list [self] tick]; bind .w <Button-1> $cb`). Every write to
  the name is a candidate: more than one write, a dynamic write, a scope alias
  in the frame, or a qualified or array name and the variable is omitted, so
  reassignment, branch joins and parameters abstain without a target.

Tcllib's `clay::define` and `tool::define` extend the TclOO member grammar.
Their definition grammar and command-name slot let the analyser record a new
class with an optional definition body and apply later definitions to an
existing class. The regular command walk, substitutions and literal loop
iterations use the same descriptor to select the definition handler.
The callback-prefix resolver uses those class and method facts in sources
such as Tcllib's `httpd.tcl`. The dialect grammars account for methods
installed by the packages at runtime. Tool also provides its own property,
variable and option declarations: in a `tool::define` body, `option` is
`::tool::define::option {name args}`, not Tk's `option` (#3175).

### LSP analysis layer (`rust/tcl-compiler/src/analyser/`)

The analyser (`oo.rs`, `class_hierarchy.rs`) recognises `oo::class create` /
`oo::define` / `oo::objdefine` during static analysis, building `ClassDef`
entries in the semantic model.  These feed the `rust/tcl-lsp-core` providers:

- **Hover** (`hover.rs`) — class hierarchy, method signatures, inherited
  methods.
- **Go-to-definition** (`definition.rs`) — method bodies and class
  definitions, including the cross-file method paths.
- **Completion** (`completion.rs`) — methods in `my` and `self` contexts.
- **Type hierarchy** (`type_hierarchy.rs`) — supertypes and subtypes, from
  the owner-aware class-hierarchy index.
- **Folding + semantic tokens** — the shared `oo_body.rs` walker, dispatching
  on `MemberKind`, never a keyword.

Every member statement — in a `TclOO` body, a snit type's or an itcl
class's — is read through its `MemberRow`, and one `match` on the row's
effect (`member_landing` in `oo.rs`) decides where it lands; the `TclOO`
fold (`apply_oo_subcommand_in`) and the snit and itcl walkers share it, and
a wrapper has no arm of its own because its shift is already in the row's
receiver and visibility.  The providers then read the recorded member, never
the keyword: a constructor's or destructor's declaring keyword is its
synthetic `<keyword>` name (`MethodDef::is_declared_by_keyword`) and what it
is its `kind`.

| Row | Lands in (`ClassDef`) | Notes |
|---|---|---|
| `Callable`, role `Method`, on the instances | `methods`, kind `method` | `method`; `private method` with visibility `private` |
| `Callable`, role `Method`, on the type object | `class_methods`, kind `classmethod` | `classmethod`, snit's `typemethod`, itcl's `proc`, `self method`; `is_self_method` when a receiver-moving wrapper put it there |
| `Callable`, role `Constructor` / `Destructor`, on the instances | `constructors` / `destructor`, named `<keyword>` | a type-object spelling (`self constructor`) is no member |
| `Callable`, role `Accessor` / `Mutator` | the methods of its side, named `<keyword -option>` | snit's `oncget` / `onconfigure` |
| `Callable`, role `Procedure` | an ordinary proc | snit's `proc` |
| `InitScript` at definition | `MemberCurrentNamespace::DefinedEntity`: the class methods, named `<keyword>`; `RuntimeReceiver`: the class's init script, walked in a class-keyed scope | snit's `typeconstructor`; `TclOO`'s `initialise` |
| `Forward`, on the instances | `methods`, kind `forward`, with its target and prepended words | a class-object forward is not recorded |
| `StateDeclaration`, on the instances | `variables`, through the slot fold | `variable`, `private variable`; `self variable` is not an instance variable |
| `Relation` | `superclasses` / `mixins` (the instances only) and each side's filter slot | the slot fold; itcl's `inherit` adds its list. An instance-side `mixin` write also updates `mixin_slot`: `AsCreated` while the metaclass-installed mixin (`oo::configurable`'s support mixin) still comes first (`-append` keeps it there), `Prepended` once another mixin precedes it, `Written` once it may be gone. Only in the first state does a written `configure` never run before the generated accessor |
| `Retraction` / `Visibility` | the named members of the row's side | `deletemethod`, `renamemethod`, `export`, `unexport` |
| `Configuration`, flag-keyed | `properties` | `property`, until its 9.0 accessors are `Callable` rows of their own |
| `Configuration` | nothing | the wrappers themselves, `definitionnamespace`, snit's `delegate` / `expose` |

The lowering reads the same row: `MethodKind::from_effect(role, receiver)`
names the IR frame a callable opens (a method on the instances, a
class-method frame on the type object or for a procedure, a constructor or
destructor on the instances; nothing for an option handler or a type-object
constructor), and a definition-time script opens a class-method frame only
under `DefinedEntity`.

### MRO algorithm (`rust/tcl-syntax/src/mro.rs`)

Method resolution order uses a linearisation matching C Tcl's algorithm.  It
lives in `tcl-syntax` so the analyser and the bytecode VM share one
implementation without the VM depending on the compiler.

### Export state vs. implementation (`ClassHierarchy::spine_map`)

External dispatch reads **two independent facts** off the linearisation, and
`TclOO` sources them from different classes:

- the **export flag**, from the *most specific* class on the receiver's
  superclass spine that *mentions* the member name;
- the **implementation**, from the first class on the full MRO that declares a
  body.

They come apart because `export` / `unexport` accept a name their class does
not define: C's `TclOODefineExportObjCmd` creates a body-less method-table
entry whose only content is the flag.  `info class methods` does not list such
an entry, so the state cannot be read off the member tables alone — the
`ClassDef::exports` / `unexports` sets (and their class-object twins) are the
record.  Oracle, byte-identical on tclsh 8.6.16 and 9.0.4:

```tcl
oo::class create Base   { method tick {} { return base } }
oo::class create Child  { superclass Base } ; oo::define Child { unexport tick }
[Child new] tick     ;# -> unknown method "tick"   (Base's public body, suppressed here)

oo::class create Base3  { method tock {} { return b3 } ; unexport tock }
oo::class create Child3 { superclass Base3 ; export tock }
[Child3 new] tock    ;# -> b3                      (Base3's unexported body, revived here)
[Base3 new] tock     ;# -> unknown method "tock"
```

`private` is not such a flag: it is a separate, class-local slot, and a
subclass's `export` cannot lift it (9.0.4).  Internal (`my`) dispatch ignores
the export flag entirely and reaches `Base`'s body in the first case above.

**Every `mixin` branch decides for itself.** C's
`AddSimpleClassChainToCallContext` enters each mixin with a *fresh copy* of
the dispatch flags, so a branch's `export` / `unexport` governs that branch
alone and never travels to another.  The dispatch is therefore a sequence of
mixin-free spines — each reachable mixin branch, then the receiver's own
`superclass` spine — and a provider answers to the flag of the **first branch
that reaches it**:

```tcl
oo::class create A      { method m {} { return A-m } }
oo::class create MBase  { method m {} { return MBase-m } }
oo::class create MChild { superclass MBase } ; oo::define MChild { unexport m }
oo::class create D { superclass A ; mixin MChild }
[D new] m           ;# -> A-m       (the mixin branch is empty; the spine answers)

oo::class create MPub { superclass MBase }
oo::class create D2 { superclass A ; mixin MPub }
[D2 new] m          ;# -> MBase-m   (a live mixin branch outranks the spine)

oo::class create NBase  { method n {} { return NBase-n } ; unexport n }
oo::class create NChild { superclass NBase ; export n }
oo::class create A2 { method n {} { return A2-n } }
oo::class create D3 { superclass A2 ; mixin NChild }
[D3 new] n          ;# -> NBase-n   (the branch's own export revives its base)
```

Branch roots are collected transitively, so a `mixin` written on a superclass
or on another mixin is walked the same way.  `ClassHierarchy::spine_map` is the
mixin-free linearisation each branch is read along — the same resolved
`superclass` edges as `mro_map`, with the mixin edges withheld, from the same
[`tcl_syntax::mro`](../../../rust/tcl-syntax/src/mro.rs) owner, so the two
orders cannot disagree about which qualified name a bare `superclass Device`
meant — and `ClassHierarchy::mixin_map` carries the owner-resolved mixin edges
that name the roots.  `WorkspaceIndex`'s `ClassEdges` is the cross-file twin,
and both dispatch folds
(`tcl_lsp_core::oo_dispatch::method_dispatch_provider` in-document,
`WorkspaceIndex::dispatch_chain` across files) read the flag the same way.

The two dispatch kinds can consequently land on **different classes** for one
receiver, and consumers must ask separately: with the `MChild` shape above,
`my m` inside `D` reaches `MBase::m` while `[list [self] m]` reaches `A::m`.

Known limit: with multiple `superclass`es the spine is walked in declaration
order and the first mention wins.  C keeps each branch's flags independent, so
a later branch disagreeing with the first is approximated rather than
modelled — the same single-linearisation approximation `mro_map` already
makes.

### VM runtime layer (`rust/tcl-vm/src/cmd_oo.rs`)

The VM manages the object/class registry at runtime:

- **Object lifecycle** — creation, destruction, per-object instance
  namespaces (`oo::Obj<N>`).
- **Method dispatch** — walks the shared MRO, handles `next`/`nextto`, and
  builds the call chain as C's `TclOOGetCallContext` does: the filter steps
  first (object mixins' filters, the object's own, then the class hierarchy's,
  mixed-in classes ahead of plain ones, each name once), then the method's
  implementations. A method that is missing, or unexported and called
  publicly, dispatches to the object's `unknown` chain with its name prepended
  to the arguments, filters still applied. The built-ins C defines as
  methods (`oo::object`'s `destroy`, `unknown` and `eval`, `oo::class`'s
  `create` and `new`) close their chains, so `next` and filters reach them;
  `eval` runs its script in a namespace frame of the object, never the
  caller's procedure frame. `variable` and `varname` act on the calling
  frame and are not yet filtered. While one of an object's filters runs,
  every chain built for that object is unfiltered for its whole length,
  helpers included (C's `FILTER_HANDLING` call-chain flag).
- **Variable binding** — `my variable`, `my varname`, private variable
  mangling using creation IDs (TIP 500).
- **Introspection** — `info object` / `info class` subcommands
  (`rust/tcl-vm/src/cmd_info.rs`).

In both runtimes a definition script runs as in C (`cmd_oo/define.rs`): in a call
frame and namespace of its own, `::oo::define` or `::oo::objdefine`, whose
commands are ordinary ones. `oo::UnknownDefinition`, the `namespace unknown`
handler of both, completes a unique prefix. A class can name other namespaces
(TIP 524, `definitionnamespace`); `oo::configurable` classes use
`::oo::configuresupport::configurableclass` and `configurableobject`. Names that
a definition mentions resolve in the namespace that `oo::define` was called from
(C's `GetClassInOuterContext`).

`superclass`, `mixin`, `filter`, `variable` and the property lists are slots:
objects of the class `oo::Slot` with native methods (`cmd_oo/slots.rs`), so a
script can call, extend or replace them.

`cmd_oo/chain.rs` builds call chains as C's `tclOOCall.c` does, mixins first,
private methods (TIP 500) only for a caller that declares them, and each
provider as late as it can come. `info object call`, `info class call`,
`self call` and the `unknown method` error read the same chains.

### Runtime object identity

`tcl_core_types::OoId` is the shared, authoritative interpreter-local identity
of an object or class. Both runtimes carry that identity through class,
superclass, mixin, method-provider, and active-call relationships; a
fully-qualified command name
is only a Tcl-facing display projection. The command-table variant carries the
same identity so rename, import resolution, and dispatch never recover an
object by spelling.

This separation matters while deleting an active namespace. Tcl unpublishes
the namespace immediately but retains its exact namespace and command
generation until the last active frame returns. A newly created namespace may
therefore publish an object at the same fully-qualified spelling while a
relative call in the retained frame still reaches the old object. OO cleanup
runs only after each exact namespace token passes its own activation check.
Commands and default object namespaces created by a delete-trace callback join
the dying command-home token and its fixed-point teardown; they do not recreate
the visible namespace tree.

Command retirement is likewise identity-based. One runtime-owned seam removes
every public, retained-generation, or hidden command variant carrying an
`OoId`, including the private `my` and `myclass` dispatchers, without touching a
same-named replacement. Unknown-method scope and registry-installed root
classification also carry `OoId`; the root's original registry spelling is
retained only as its dialect-availability key. `OoId` has no universal missing
or default value because allocation policy belongs to each runtime.

Command mutation keeps the exact `OoId` and command generation together across
visible, retained-generation, and hidden tables, including rename, hide,
expose, replacement, and deletion. Trace sidecars carry the same generation.
Callback-bearing lifecycle phases re-resolve that generation before unlinking,
and discard only its sidecars, so a moved old object is still destroyed while a
newer replacement at the same spelling and its traces survive. The standalone
implementation lives in `runtime/rust/src/cmd_oo.rs`; its namespace-generation
lifecycle is owned by `runtime/rust/src/interp.rs` and
`runtime/rust/src/namespace.rs`.

## Test conformance

The behavioural suites live in `rust/tcl-vm/tests/cmd_oo_e2e.rs` and
`runtime/rust/src/cmd_oo.rs` / `cmd_namespace.rs` (tclsh-pinned end-to-end
vectors), the `tclsh_parity` vectors `tcloo_*.tcl`, checked against each
installed tclsh and in both runtimes unless `runtime.skip` names them, plus the analyser's OO suites
(`rust/tcl-compiler` `analyser`/`oo` tests, `mro_lattice_adversarial.rs`).
Reference results captured from real tclsh 8.4–9.0 are queryable via the
`test-results` skill (`tests/test_reference/<version>/`, written by
`scripts/capture/test_results.sh` on demand — not checked in).

## Key files

| File | Role |
|------|------|
| `rust/tcl-vm/src/cmd_oo.rs` | OO runtime (object/class registry, dispatch, introspection) |
| `rust/tcl-vm/src/cmd_oo/define.rs` | `oo::define`, `oo::objdefine` and their commands |
| `rust/tcl-vm/src/cmd_oo/slots.rs` | `oo::Slot` and the built-in slots |
| `rust/tcl-vm/src/cmd_oo/chain.rs` | Call chains, method visibility and filter order |
| `rust/tcl-vm/src/cmd_oo/helpers.rs` | Class delegates, `oo::Helpers`, `oo::singleton` |
| `rust/tcl-vm/src/cmd_info.rs` | `info object` / `info class` introspection |
| `runtime/rust/src/cmd_oo.rs` | Standalone OO registry, lifecycle, dispatch, and introspection |
| `runtime/rust/src/cmd_oo/define.rs` | Standalone definition commands and definition frames |
| `runtime/rust/src/cmd_oo/slots.rs` | Standalone `oo::Slot` and the built-in slots |
| `runtime/rust/src/interp.rs` | Standalone command identity and namespace-finalisation integration |
| `rust/tcl-syntax/src/mro.rs` | MRO linearisation (shared analyser ↔ VM; also each mixin-free branch spine) |
| `rust/tcl-lsp-core/src/oo_dispatch.rs` | In-document dispatch entry + effective export state |
| `rust/tcl-lsp-core/src/workspace_index.rs` | Cross-file dispatch chain (same fold, workspace records) |
| `rust/tcl-compiler/src/analyser/oo.rs` | Static OO analysis (class/method extraction) |
| `rust/tcl-compiler/src/analyser/class_hierarchy.rs` | Owner-aware hierarchy index + one-hop class resolution |
| `rust/tcl-registry/src/definer.rs` | Definer body grammars (TclOO / snit / itcl as data) |
| `rust/tcl-lsp-core/src/oo_body.rs` | Shared member walker (folding, semantic tokens) |
