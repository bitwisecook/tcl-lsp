# KCS: W140 — Target interpreter is never created in this file

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser warn that an `interp eval` targets an interpreter that is never created?

## Why

An interpreter path names a child interpreter that must exist before any
`interp eval` into it — evaluating into a path that was never
`interp create`d raises `could not find interpreter "name"` at run time
(pinned against tclsh 9.0.4).  The analyser tracks each literal
`interp create` / `interp delete` in the file, so an `interp eval` whose
literal path matches no live creation is flagged.  When any `interp`
operation in the file uses a dynamic path (`interp create $name`),
interpreter existence becomes unknowable and the warning abstains
entirely.

## Symptoms

- A yellow squiggle under the interpreter path word of an `interp eval`, with
  the message "interpreter 'worker' is never created in this file — `interp
  eval` will raise `could not find interpreter`".
- Where the file created the interpreter and then deleted it, the message says
  "is deleted before this call" instead.

## Example that triggers it

```tcl
interp eval worker { puts hi }
```

The analyser reports **`W140`** on `worker`.

## Fix

```tcl
interp create worker
interp eval worker { puts hi }
```

## Creations inside procedures

A creation inside a procedure happens only when the procedure runs.

- An `interp eval` inside a procedure body runs when that procedure is called,
  after the whole file has loaded, so any creation anywhere in the file counts.
- An `interp eval` the file runs while loading counts a procedure's creation
  only when the procedure may run before the eval. The file may run it there
  by name, directly or through procedures that call it, or through a command
  no name shows: a computed head such as `$cmd` or `[lindex {New} 0]`,
  `eval $cmd`, or a sourced file, from which point any procedure may run. A
  reference the analyser records also counts from its own place, such as a
  callback `after 0 New` (it runs once the file enters the event loop, as at
  `update`) or an alias target; so does a reference to any procedure further
  up the chain of calls. The procedure's name in a comment or a string runs
  nothing, and does not count.
- `rename` moves the command that handles an interpreter, not its path: after
  `interp create c; rename c d`, `d eval` and `interp eval c` work, while
  `interp eval d` fails with `could not find interpreter "d"`. So a rename
  creates no interpreter, and `interp delete c` still deletes it.

Tcl 8.4 to 9.1 all fail this file, and W140 flags it:

```tcl
proc New {} { interp create worker }
interp eval worker { puts hi }
```

## Deletions inside procedures

A deletion inside a procedure counts when it surely runs before the eval, in
the same body or in a procedure called before it. Tcl 8.4 to 9.1 all fail this
file, and W140 flags its last line:

```tcl
interp create worker
proc Remove {} { interp delete worker }
Remove
interp eval worker { puts hi }
```

The analyser does not warn where it cannot show that the deletion runs: the
call or the deletion is conditional, the procedure may return first, or the
procedure is redefined, imported over or renamed. It also does not warn where
something between the deletion and the eval may create the interpreter again,
such as a computed command or a sourced file, or asks whether it exists with
`interp exists` or `interp children`.

## Scripts held in a variable

`eval $script` and `switch -- $value $arms` run text the file wrote elsewhere.
Where the analyser knows the value, it reads the script Tcl would run. Where it
does not, a creation of that interpreter written anywhere in the file may be
the one that runs, so it does not warn.

## When it does not fire

- **A dynamic path anywhere in the file.** One `interp create $name` makes
  interpreter existence unknowable, and the check abstains for the whole file.
- **A grandchild reached by its full path.** Paths are relative to the current
  interpreter: an `interp create t` inside `interp eval s { … }` creates
  `{s t}`, which a top-level `interp eval {s t} { … }` reaches cleanly.

A deleted path must be re-created before the next `interp eval` into it.

## How to suppress

Add `# noqa: W140` on the line **above** the offending command. You can also
turn the code off for a project with `disabled = W140` under `[diagnostics]`
in `.tcl-lsp.ini`, or in your editor with `tclLsp.diagnostics.W140` set to
`false`. See
[how to turn a diagnostic off](../kcs-howto-suppress-diagnostics.md).

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W123`, `W129`, `T105`
