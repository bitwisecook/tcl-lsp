# KCS: W160 — object name is taken

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser say that my object or class cannot be created?

## Why

`CLASS create NAME` never replaces a command. When `NAME` is a class, an object,
a procedure or a Tcl command already, Tcl raises `can't create object "NAME":
command already exists with that name`. (`proc` is different: it replaces what
was there.) An empty name is refused too.

## Example that triggers it

```tcl
oo::class create Account {}
oo::class create Account {}
```

## Fix

Choose another name, use `oo::define` to extend the class that exists, or
`destroy` the old one first.

## Where it does not fire

The analyser follows the commands that run one after the other when the file is
loaded. It says nothing after a command that could have removed the name, such
as `rename`, `destroy`, `source` or a loop, nor for a creation inside `if`,
`catch` or a procedure.

## How to suppress

Add `# noqa: W160` on the line **above** the command, or
`# tcl-lsp: disable=W160` at the top of the file.

## Related

- [KCS codes index](README.md)
- [W315 — class definition cannot run](kcs-diagnostic-w315-class-definition-cannot-run.md)
