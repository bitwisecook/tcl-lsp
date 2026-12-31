# KCS: W161 — not a class or object

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser say that a name is not a class, or not an object?

## Why

`info class`, `info object` and `oo::copy` work only on classes and objects. For
a procedure Tcl raises `NAME does not refer to an object`; `info class` on an
object that is not a class raises `"NAME" is not a class`.

## Example that triggers it

```tcl
proc total {items} { … }
info class methods total
```

## Fix

Name the class or object you mean. To look at a procedure use `info args` and
`info body`. To test a name first, use `info object isa object NAME`, which
answers 0 instead of failing.

## Where it does not fire

The analyser follows the commands that run one after the other when the file is
loaded, as for [W160](kcs-diagnostic-w160-name-is-taken.md). It says nothing
about a name it did not see created, nor inside `if`, `catch` or a procedure.

## How to suppress

Add `# noqa: W161` on the line **above** the command, or
`# tcl-lsp: disable=W161` at the top of the file.

## Related

- [KCS codes index](README.md)
- [W160 — object name is taken](kcs-diagnostic-w160-name-is-taken.md)
