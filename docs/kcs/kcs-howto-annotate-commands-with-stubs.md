# KCS: How do I annotate an external Tcl command with a stub?

> **Audience:** User
> **Type:** How-To

## Applies to

VS Code, Zed, JetBrains, Neovim, Helix, Emacs, Sublime Text, tcl-lsp CLI

## Question

How do I tell tcl-lsp about a command from a third-party Tcl library — one
whose source the analyser cannot see — so that the call graph and trait
inference treat its arguments correctly?

## Before you start

- The command lives outside the workspace (a shared library, a C extension,
  an EDA-vendor builtin).
- You know the command's argument shape and which arguments are scripts,
  expressions, or variable names.
- You have write access to the file that calls the command, or to a
  workspace-wide stubs file.

Stubs are the quick fallback: no subcommands, no arity checking,
just enough for the analyser to stop calling a command unknown. For the
full treatment — hover, options, subcommands, version gates — write a
[SpecTcl pack](kcs-howto-write-a-tclspec-pack.md) instead. A pack's `arg
-role` values are almost the same words as a stub's roles below (`body` →
`Body`, `var` → `VarWrite`, `var_read` → `VarRead`, and so on), so a stub
you already have is a quick starting point for one.

## Answer

Stubs are declared either inline in the Tcl file that uses the command, or
in a sidecar stubs file. Both forms use the same syntax. The analyser merges
the declared signature into the command surface for the duration of
analysis, so the call graph and the argument-role inferencer see the stubbed
command as if it were built in.

### Inline stubs (one file)

Wrap the declarations in a `# tcl-lsp: stubs-begin` / `# tcl-lsp: stubs-end`
block. A `# tcl-lsp: stub` line outside the markers declares nothing and
draws `W153`.

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub db_eval {sql script:body} -barrier
# tcl-lsp: stubs-end

proc on_row {} { ... }

proc main {} {
    db_eval "SELECT name FROM t" {on_row}
}
```

After this, `db_eval` stops being reported as an unknown command and its
`script` argument is analysed as a Tcl script rather than an opaque string:
the commands inside it resolve, and `tcl callgraph` reports the edge
`::main → ::on_row`, so a proc called only from inside the script is not
dead code.

### Sidecar stubs file (whole workspace)

A sidecar is named after the **dialect**, not after the library:
`<dialect>.tcl.stubs`, where `<dialect>` is the dialect profile the file is
analysed under — `tcl8.6.tcl.stubs`, `f5-irules.tcl.stubs`,
`synopsys-eda-tcl.tcl.stubs`, and so on. A file named after the library
(`sqlite.tcl.stubs`) is never loaded.

tcl-lsp looks in the analysed file's own directory first, then each parent
directory, and uses the **nearest** match. Put a broad bundle at the
workspace root, and override it closer to a subproject if you need to.

Each non-comment line is one declaration; the `#` prefix and the `tcl-lsp:`
tag are not used in this form:

```
stub db_eval {sql script:body} -barrier
stub sqlite3 {name path}
stub redirect {?-file? filename body:body}
```

A declaration in the file being analysed beats a sidecar declaration of the
same name.

### Stub syntax

```
stub <command-name> {arg1:role arg2 ?optArg:role?} ?flags...?
```

The braced argument list is required — `stub NAME` on its own is ignored.
Declaring the same command twice keeps the last declaration.

Argument roles (after the `:`):

| Role             | Meaning                                              |
|------------------|------------------------------------------------------|
| `body`           | Tcl script body — recursively analysed               |
| `expr`           | Expression (expr sub-language)                       |
| `var`            | Variable name written by the command                 |
| `var_read`       | Variable name read without modification              |
| `name`           | Symbolic name (proc name, namespace name)            |
| `pattern`        | Pattern or regex                                     |
| `channel`        | Channel identifier                                   |
| `command_prefix` | A command prefix the command invokes as a callback   |
| `value`          | Generic value (default when no role is specified)    |

A declared role reaches the analysis through the same path a shipped command
spec's does, so the two behave alike:

- `body` — the word is analysed as a script. Its commands resolve (an unknown
  one inside it draws its own hint), and the procedures it calls become
  outgoing edges of the enclosing proc in the call graph.
- `expr` — the word is an expression, so it draws the expression diagnostics
  (an unbraced operand is a double-substitution risk, `W100`), and a
  `[cmd …]` substituted inside it is a call even when the operand is braced.
- `command_prefix` — the word names a proc the command calls back, so that
  proc is an edge of the caller and is not dead code.
- `var` — the word names a variable the command writes, so it is defined from
  that call onwards and reading it afterwards is not "read before it is set"
  (`W210`).

A `body` or `command_prefix` word also counts as a *caller*: a proc called
from inside a declared script, or named by a declared callback, may be handed
anything at run time, so its parameters are not folded to the literal the
file's other call sites happen to agree on.

Roles follow the call, not the declaration text. An optional slot the call
leaves out shifts every role after it, so `stub fetch {?table? row:var}`
called as `fetch out` writes `out`.

One exception: a body that would run somewhere other than the calling frame
and namespace is analysed on its own terms, so it never contributes an edge
to a same-named proc in the caller's namespace.

An argument wrapped in `?...?` is optional. A role that is not in this table
throws the whole declaration away, so check your spelling if a stub seems to
have no effect.

### Flags

A flag after the argument list states how the command behaves, and tcl-lsp
treats the stubbed command the way it treats a built-in command that behaves
the same way:

- `-loop` — it runs its body repeatedly. With an `expr` condition and a
  `body` argument it is checked like `while`: a condition that is always
  false draws `W240`, and one that is always true with no way out of the body
  (`break`, `return`, `error`, …) draws `W241`.
- `-pure` — it has no side effects. A proc that only calls it is pure, so
  `set a [thatproc …]` into a variable nothing reads is offered for removal
  (`O126`).
- `-mutator` — it reads its variable, then rewrites it, like `lappend`. The
  value stored before the call is still used, so the earlier `set` is not
  reported as a dead store (`O109`).
- `-unsafe` — it is unsafe in a safe interpreter, like `exec`. Calling it
  inside `interp eval` of a safe interpreter draws `W129`.
- `-scope_alias` — it links the variable names it takes to variables
  elsewhere, like `upvar`. Any of them may be changed from another scope, so
  tcl-lsp stops assuming what a later `$name` holds.
- `-barrier` — it can reach the calling scope's variables by name, like
  `vwait`. The minifier leaves the names of that scope's variables alone.
- `-extension` — a native (C) extension registers it, so nothing is known of
  it. tcl-lsp assumes the worst on every axis it can: the command may run any
  argument as a script, read or change anything, set traces, and is hidden in a
  safe interpreter (`W129`), never pure and a barrier to the minifier. The other
  flags then narrow that: `-pure` or `-mutator` say what the command does, and
  with them it is no longer assumed to run code; it stays hidden in a safe
  interpreter whatever you write. An `-extension` stub is never a plain stub
  (see `-frame` below), so it may still reach its caller's variables, and the
  minifier renames no variable where one is called.

A stub without flags says nothing about behaviour, so tcl-lsp assumes the
worst: the command may read or change anything.

Two things a flag does not do yet: `-pure` does not make
`set a [mypure $x]` removable when you write the call directly (only through
a proc, as above), and no flag changes how the SSA passes treat the call.

### What the command does to the caller's variables (`-frame`)

`-frame` says whether the command can touch the variables of the procedure
that calls it:

- `-frame own` — its code runs in a frame of its own, as a procedure's does.
- `-frame none` — it runs no code that reaches a frame at all.
- `-frame caller` — it sets variables of the procedure that calls it, under
  names you do not write in the call, as `argparse` does.

`-frame own` and `-frame none` promise that the command sets and reads none of
the caller's variables, and no global or namespace variable either. A command
that touches a global by name (`global x`, `upvar #0`, `$::x`) or reads its
caller's variables needs no `-frame` at all, or `-frame caller` if all it does
is set them.

Without `-frame`, tcl-lsp cannot know, so it assumes the command may reach
into the caller as `upvar 1` or `uplevel 1` would. That costs precision in
every procedure that calls it: a local set before the call is treated as
unknown after it, so a condition on it is never reported as always true or
false (`I230`), a store before it is never reported as unused (`W211`), and
`tcl minify --compact` renames no variable in the file. With `spy` defined
elsewhere as `uplevel 1 {set local 2}`, `proc main {} {set local 1; spy;
return $local}` returns 2 on Tcl 8.4 to 9.1, and returned 1 once `local` was
renamed.

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub db_query {sql} -frame own
# tcl-lsp: stubs-end

proc q {} {
    set g 5
    db_query {select 1}
    if {$g == 5} {puts five} else {puts other}   ;# I230: always true
}
```

Without `-frame own`, or with `-frame caller`, `q` draws no `I230`: the call
may have changed `g`. `tcl opt` and the editor's **Tcl: Apply All
Optimisations** command read the same declarations, including the nearest
sidecar, so with `-frame own` they remove the `else` branch.

`-frame own` and `-frame none` take effect only on a plain stub: every
argument a `value`, `name`, `pattern` or `channel`, and no flag but `-pure`
or `-unsafe`. A stub with a script, expression, callback or variable argument,
or another flag, is still treated as possibly reaching the caller, whatever
its `-frame`. A `body` argument is treated as a script that runs where the
command is called, as a built-in command's body is, so the call still affects
what tcl-lsp knows of every variable.

A `W123` hint on an unknown command says the same thing wherever the call
makes tcl-lsp forget the variables it holds, and names the stub that would
keep them.

### Stubbing a command tcl-lsp already knows

A stub can declare a command tcl-lsp ships, and then the stub wins for that
file: its argument roles and flags are the command's, and a role the built-in
command has that the stub does not declare is gone. `stub after {ms script}`
makes `after`'s script a plain value, so the procs it calls are no longer
edges of the caller. A stub has no subcommands, so it replaces what
tcl-lsp knows about each subcommand as well: after `stub dict {args}`,
tcl-lsp no longer knows that `dict set d k v` reads `d` before it writes
it. The built-in command's security facts stay: a stub for `exec` cannot
make it safe. An inline stub for a built-in draws `W116`, because it is
usually a mistake.

### What a stub does not do

- **It does not add ensembles.** There is no subcommand form: `stub db eval
  {...}` is not a valid declaration and is silently ignored. Give each
  entry point its own top-level name, or leave the ensemble unstubbed.
- **It does not turn on arity checking.** A stub declares a name so the
  analyser stops calling it unknown; it does not make tcl-lsp count the
  arguments you pass. Where a stub shadows a built-in command, it
  *suppresses* the built-in arity and subcommand checks instead.
- **It does not carry types or options, and its only side effects are the
  ones its flags state.** The rest needs a real registry entry — see
  [how to add a library to the command registry](kcs-howto-add-command-registry-package.md).

### Expression-function and operator stubs

Custom math functions or infix operators in the `expr` sub-language are
stubbed separately:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub expr-func sizeof 1
# tcl-lsp: stub expr-op  starts_with 2
# tcl-lsp: stubs-end
```

The numeric argument is the arity. It defaults to 1 for a function and 2 for
an operator when you leave it out.

## How to tell it worked

- Run `tcl diag <file>` and confirm the `W123 Unknown command` hint on the
  stubbed command is gone.
- Run `tcl callgraph <file>` and check that the procs the stubbed command
  reaches — called from inside a `body` argument, named by a
  `command_prefix` argument, or substituted inside an `expr` argument —
  appear as outgoing edges from the caller.
- Run `tcl diag <file>` and check that a variable the stub declares `var` no
  longer draws `W210 Variable '…' is read before it is set` where the
  command writes it.
- For a flag, check the finding the table above names: a `-loop` stub called
  as `name 1 {…}` with nothing leaving the loop draws `W241`, and an
  `-unsafe` stub called inside a safe interpreter draws `W129`.
- For `-frame own`, check that a condition on a variable set before the call
  is reported as always true or false (`I230`) where it was not before.
- Open the file in your editor and confirm the stubbed command no longer
  raises the "unresolved command" hint.
- For a sidecar, confirm the filename matches the dialect the file is
  analysed under — a mismatch is the most common reason a sidecar appears to
  be ignored.

## Related

- [How to write a SpecTcl pack](kcs-howto-write-a-tclspec-pack.md) — the
  fuller replacement for a stub, once you need subcommands or options.
- [How to add a third-party Tcl library to the command registry](kcs-howto-add-command-registry-package.md)
- [KCS: What annotations does tcl-lsp understand?](kcs-qa-tcl-lsp-annotations.md)
- [How to suppress diagnostics inline](kcs-howto-suppress-diagnostics.md)
- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
