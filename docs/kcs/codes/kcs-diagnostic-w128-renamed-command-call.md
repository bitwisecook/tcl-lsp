# KCS: W128 — Command called after it was renamed or deleted earlier in this file

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, cfg

## Profiles

default

## Question

Why does the analyser warn that I am calling a command that was already renamed or deleted?

## Why

In Tcl, `rename` can remove or replace a command. If a command was bound in this file (as a proc or built-in) and was later `rename`d away, any subsequent call to the original name does not raise an immediate error — it falls through to the `unknown` handler. That handler may do nothing useful or may raise a confusing secondary error. The analyser tracks this flow-sensitively: only names that were actually bound in the current file are flagged; calls to external library commands that were never defined here remain silent.

## Symptoms

- A yellow squiggle appears under the command call, with the message: "Command 'myproc' was renamed or deleted earlier in this file; this call falls through to the 'unknown' handler."

## Example that triggers it

```tcl
proc myproc {} { return 1 }
myproc
rename myproc gone
myproc
```

The analyser reports **`W128`** on the final `myproc` call.

An object's `destroy` deletes its command in the same way, so calling the
object again afterwards is reported too, unless the object, its class, an
ancestor or a mixin defines its own `destroy`.

The same holds for an object in a variable. `set o [Account new]`, `$o destroy`
and `$o report` in one script, or in the body of one procedure or method, give
the message "The object in '$o' was destroyed earlier in this script, and its
command with it". Anything in between that could store another object in `o`,
or make the command again, keeps the analyser silent.

## Fix

```tcl
proc myproc {} { return 1 }
myproc
rename myproc gone
gone
```

Call the command under its new name after the `rename`, or remove the stale call.

## How to suppress

Add `# noqa: W128` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [cfg](../../GLOSSARY.md#cfg)
- Related codes: `W001`, `W002`
