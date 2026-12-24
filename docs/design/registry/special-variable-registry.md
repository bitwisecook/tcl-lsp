# Special-variable registry

> **Audience:** Maintainer / Contributor
> **Type:** Design — data-structure / contract

The special-variable registry (`tcl_registry::special_vars`) is the single
source of truth for the globals an interpreter, its `init.tcl`, or the platform
inject into every Tcl program — `auto_path`, `env`, `errorInfo`, `tcl_platform`,
the command-line `argv`/`argc`/`argv0`, and the F5 iRules `static::` namespace.
It exists so the analyser, the taint / side-effect passes, and the LSP hover
provider reason about these variables from one dialect-versioned table instead
of hardcoding name lists.

## Why a registry

Special variables differ from user variables in ways the analysis must respect:

- A **write is observed by the runtime** even when the script never reads the
  value back. `set auto_path …` configures the package auto-loader; flagging it
  as a dead store (W220) or unused variable (W211) is a false positive.
- **Startup readability is lifecycle-specific.** `SPECIAL_VARS` describes the
  recognised runtime-sensitive vocabulary, while `initially_bound` and
  `lazily_readable` record the narrower set a default host makes readable
  before user code. W210 consumes those facts only for the initial global SSA
  version; a same-named procedure local or a value removed with `unset` still
  warns.
- `native_error_storage` names the globals an error completion writes: both
  `errorCode` and `errorInfo` in C Tcl and its forks, `errorCode` alone in
  Jim, whose `catch` sets it to `NONE` even when the body succeeds.
- The default-host qualification matters: Tcl 8.4's successful stock
  `Tcl_Init` runs `init.tcl`, which seeds `errorCode` and `errorInfo`, and sets
  `tcl_libPath` itself (`tclUnixInit.c` / `tclWinInit.c`) before doing so; a
  bare `Tcl_CreateInterp`, failed/overridden initialisation, and Tcl 8.5+ do
  not provide those entry facts — 8.5's `tclInterp.c` records `tcl_libPath` as
  "OBSOLETE: This variable is no longer set by Tcl", and no later release
  restores it. `auto_index` is similarly not a startup binding:
  interactive or auto-loader activity can materialise it later, but a normal
  script's direct read remains undefined.
- A **write can carry an interpreter side effect** beyond the variable slot
  (`set tcl_precision …` changes float formatting; `set env(X) …` mutates the
  process environment).
- A **read can be a taint source**: `env`, `argv`, and `argv0` are
  attacker-influenced external input, so `exec $env(CMD)` is a tainted flow.

The set is **dialect-versioned**, exactly like `CommandSpec`: it is a
`SpecSurface` membership table, because standard Tcl, iRules, Tk, Expect, and the
EDA shells expose slightly different sets.

## Data model

Each entry is a `SpecialVarSpec`:

| Field | Meaning |
|---|---|
| `name` | Bare name, no `$` / `::` (`auto_path`, `tcl_platform`, `static`). |
| `kind` | `Scalar`, `Array`, or `Namespace` (iRules `static::`). |
| `access` | `ReadOnly` vs `ReadWrite` — informational (hover). |
| `origin` | Provenance for hover grouping (`Interpreter`, `AutoLoader`, `Platform`, `Environment`, `Dialect`). |
| `surface` | The `SpecSurface` rows on which the variable exists. |
| `initially_bound` | Dialects in which the default host has bound the global before user code. |
| `lazily_readable` | Dialects where a core read trace materialises an otherwise-unbound value. |
| `startup_binding` | Why the entry is readable (`Interpreter`, `TclInit`, `TclMain`, `AppInit`, `ReadTrace`, or `None`). |
| `keys` | Known array keys, each with its own surface (per-key version gating). |
| `externally_read` | A write is runtime-observed → not a dead store / unused variable. |
| `cmp_unsafe` | iRules: plain access demotes the virtual server from CMP; use `static::`. |
| `write_effect` | `Option<SideEffectTarget>` — the interpreter state a write mutates. |
| `read_taint` | `Option<TaintColour>` — the taint a read produces (external input). |
| `summary` | One-line hover prose. |

Array keys carry their own surface, so `tcl_platform(pointerSize)` is Tcl
8.5+, `tcl_platform(pathSeparator)` is Tcl 8.6+, and
`tcl_platform(tmmVersion)` is iRules-only. Build-only keys such as `threaded`
and `debug` are not advertised by a release-only profile.

## Where the query point comes from

The query helpers take a **point** — one family at one release, plus the
packages in play — never a dialect string. `surface_query_for_profile` is
the one door: the LSP/CLI ingress resolves the dialect name once (through
`tcl_registry::model::ingress`) and threads the resolved
`&'static DialectProfile`.

- No profile resolved — an unrecognised name, empty, generic `"tcl"`,
  config-only `"f5-bigip"` — answers the permissive `PLAIN_TCL` profile's
  own point.
- The **restricted** F5 iRules runtime asks at its own family's point — it
  provides none of the command-line / auto-loader / environment globals, so
  `env` / `argv` / `auto_path` are not recognised there. iApps instead asks
  at its documented host-Tcl release, so standard Tcl facts apply where
  evidenced.
- A specific Tcl version (`tcl8.6`) asks at exactly that release, so per-key
  version gating stays precise.
- Every other parseable dialect is a Tcl **superset** (Tk, Expect, EDA shells,
  BPF): its bit is widened with `ALL_TCL` so the standard globals are recognised
  there in addition to its own.

## Query API and consumers

The crate exposes name + dialect queries; consumers never hold their own list:

- `is_special_var(name, dialect)` — availability / metadata lookup; it does
  not imply an initial value.
- `is_readable_at_startup(name, dialect)` — the lifecycle-aware W210 entry
  fact, applied only to the initial global SSA version by `tcl-compiler`.
- `special_vars_for_dialect(dialect)` — the dialect's whole set. The
  existence rung (`ExistenceRun` in `tcl-compiler`'s `sccp.rs`, inside the
  fixed point that decides `[info exists X]` / `[array exists X]`) reads the
  same registry through `special_var_in_dialect` and `is_initially_bound`.
  In the **initial global frame** the body is the interpreter's global
  namespace, so a recognised special variable the body never assigns is not
  provably absent: it may be startup-bound (`argv`), materialised by a later
  runtime event (`errorInfo` after a `catch`, `auto_index` after an
  auto-load), or read-traced (`tcl_precision` on Tcl 8.x). It enters
  `MayBound`, or `Bound` where the registry says it is initially bound,
  rather than `Unbound`, which keeps I230 quiet and stops the optimiser
  rewriting `if {[info exists argv]} …` to `if {0} …`. Inside a procedure
  the same spelling is an ordinary fresh local and folds; an explicit
  `global` alias there enters `MayBound` as every scope alias does.
- `is_externally_read(name, dialect)` — dead-store (W220) and unused-variable
  (W211) suppression.
- `special_var_write_effect(name, dialect)` — `classify_variable_assignment`
  attaches this as an extra `SideEffect` on the write, so effect analysis and
  dead-code elimination treat `set auto_path …` as an interpreter-state
  mutation, not a removable assignment.
- `special_var_read_taint(name, dialect)` — the taint pass (`seed_entry_taints`)
  seeds the version-0 (external) read of `env` / `argv` / `argv0` as tainted, so
  a flow into a code-execution sink fires T100. A later local `set env …`
  writes a higher SSA version, so a shadowed read is unaffected.
- `special_var_in_dialect` / `special_vars_for_dialect` — the LSP hover provider
  (`tcl-lsp-core`) renders a variable's summary, dialect-gated array keys, and
  the iRules CMP-safety note.

The registry face of these queries is `CommandRegistry::special_vars()` —
the rows loaded packs declared, then the shipped table — with
`special_var`, `special_var_in_dialect`, `special_vars_for_dialect`,
`is_readable_at_startup`, `is_initially_bound`, `is_lazily_readable` and
`is_externally_read` beside it. A consumer holding the registry
generation it walks under (the analyser's `set auto_path` / `lappend
auto_path` record, which reads `auto_path`'s `VarAccess` there) asks the
registry, so a pack's row answers as a shipped one does. The free functions
above read the shipped table alone, for the consumers that hold no
registry; W210's startup read, the existence rung's entry state, the
`[info exists]` fold and the taint seed read the registry's faces.

## Declaring one in a pack

A `SpecTcl` pack declares a special variable with a pack-level statement:

```tcl
special_var NAME -kind K -access A -origin O ?-dialects {…}? ?-startup B?
```

- `-kind` is `Scalar`, `Array` or `Namespace`; `-access` is `ReadOnly` or
  `ReadWrite`; `-origin` is `Interpreter`, `AutoLoader`, `Platform`,
  `Environment` or `Dialect`. All three are required: a row missing one is
  dropped with a notice rather than defaulted, since a guessed kind or
  access would state a fact the pack never made.
- `-dialects` gates the variable's existence exactly as a command's
  `dialects` row does; a row naming none takes the pack's `default
  dialects`, else every Tcl release, and a row whose `-dialects` names
  nothing this build knows is dropped rather than widened.
- `-startup` is the lifecycle event that makes the variable readable before
  user code: `None` (the default), `Interpreter`, `TclInit`, `TclMain`,
  `AppInit` — each binding it on the row's own dialects
  (`initially_bound`) — or `ReadTrace`, a core read trace materialising it
  on first read (`lazily_readable`).
- The row's other facts take the shipped table's empty values: no known
  array keys, no runtime-observed write, no write effect, no read taint, no
  hover summary.

The loader builds a `SpecialVarSpec` from the row and the installer adds it
to the pack's registry generation (`CommandRegistry::insert_special_var`);
a row naming a variable the shipped table has shadows the shipped row in
that generation. Two rows for one name keep the first, with a notice.

## Extending the table

Adding a variable — or a dialect's variant of one — is an edit to
`SPECIAL_VARS`, not a new branch in a consumer. A new dialect's globals are new
rows carrying that dialect's surface; a version-gated array key is a new
`SpecialVarKey` with the version's own surface rows. A new startup binding must
also state whether it comes from interpreter creation, `Tcl_Init`, `Tcl_Main`,
application initialisation, or a lazy read trace; availability alone must not
silence W210.
