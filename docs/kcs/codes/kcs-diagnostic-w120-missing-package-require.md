# KCS: W120 — Why does the analyser want a package require?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn that a command is used without a corresponding `package require`?

## Why

Without an explicit `package require`, the command may not be available at runtime. Adding the require makes the dependency visible, ensures the package is loaded, and helps other tools track dependencies.

## Symptoms

- A yellow squiggle under the command, with the message "\"http::geturl\" requires `package require http`".

## Example that triggers it

```tcl
set tok [http::geturl "https://example.com"]
```

The analyser reports **`W120`** on the `http::geturl` call.

## Fix

```tcl
package require http
set tok [http::geturl "https://example.com"]
```

Add the appropriate `package require` before first use of the command.

## Multi-file projects — inheriting requires from an entry file

A project often has one "entry" file that runs the `package require`s
and then `source`s its individual modules. Those modules use the
required commands without a `package require` of their own. The server
does **not** flag them, for two reasons:

1. **Automatic (no configuration).** The server builds a workspace
   `source` graph from the `source FILE` statements it finds. A module
   inherits the `package require`s of every file that (transitively)
   `source`s it, so a `package require Tk` in the entry file covers the
   module it sources. Only literal `source path.tcl` targets are
   followed — a computed `source $dir/x.tcl` cannot be resolved
   statically.

2. **Explicit entry points.** When the automatic path can't help — for
   example the entry file uses a computed `source` path — list the
   entry files in `.tcl-lsp.ini`:

   ```ini
   [project]
   entryPoints =
       main.tcl
       src/app.tcl
   ```

   Their combined `package require`s are then treated as available
   across the whole project, and the automatic `source`-graph
   inheritance is turned off. See
   [what config sections are valid](../kcs-qa-what-config-sections-are-valid.md).

## Commands that only a test shell has

Tcl's own test files use commands such as `testobj` and `testevent`. No package
gives these to a plain `tclsh`: they are compiled into the `tcltest` program
that `make tcltest` builds in Tcl's source tree, as package `Tcltest` (8.x) or
`tcl::test` (9.x). For such a command the message says so, and there is no
quick fix. The file has to run with `tcltest FILE` instead of `tclsh FILE`, for
example with `tcl test --shell tcltest FILE`.

A test file normally guards these tests with a constraint, and then the warning
does not appear:

```tcl
testConstraint testobj [llength [info commands testobj]]
test obj-1.1 {needs the test shell} testobj {
    testobj freeallvars
} {}
```

With `tclsh` the test is skipped, and with `tcltest` it runs.

## Packages that are only a binary extension

Some packages ship no Tcl at all — their `pkgIndex.tcl` just `load`s a
shared object, and the directory holds nothing else:

```tcl
package ifneeded pix 0.8 [list apply {dir { load [file join $dir libpix.so] Pix }} $dir]
```

The server treats such a package as **known but opaque**: requiring it is fine
and nothing complains about the package itself, but which commands it installs
cannot be worked out without running it, so no claim is made either way.
Requiring one does not silence W120 for other packages in the same file.

## A W120 that clears itself a moment after a workspace opens

A module that inherits its `package require` from an entry file can briefly
show a false-positive W120 while the server is still scanning the workspace
for `source` ancestors and package providers. The server re-checks every open
document once that scan completes, so it clears itself within the startup
window — no edit or restart needed. One that persists after the server goes
idle is a bug; report it with the workspace layout.

## The quick fix, and when it is offered

Two things can offer to add a `package require`, and both need evidence.

**W120's own fix** is precise: the diagnostic already knows, from the command
registry, exactly which package the command belongs to. Applying it inserts
the require line at the top of the file.

**The suggestion for a command the registry does not know** is the fallback,
and it is offered only when *all* of these hold:

- the cursor is on a **command head** — an actual call, not a mention of the
  same identifier in a comment, a quoted or braced string, an argument word,
  or the name word of a `proc` definition;
- the head is written out literally, not computed (`$cmd`, `[pick]`);
- the head's leading namespace **exactly** names a package the registry
  knows — `json::write` is evidence for `json`; `jsonify` is evidence for
  nothing;
- nothing else in the workspace answers to that name (no registry command, no
  same-file or imported definition, no static `rename` or `interp alias`);
- the file contains no computed `package require` or `load`, which could
  register the command at run time;
- the package is not already required.

Applying either fix **loads the package and runs its initialisation code**,
so neither is applied by
[Fix All Safe Issues](../kcs-qa-what-does-fix-all-safe-issues-apply.md) —
both are classified behaviour-hardening, and you accept them one at a time.

## How to suppress

Add `# noqa: W120` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W001`, `W002`
