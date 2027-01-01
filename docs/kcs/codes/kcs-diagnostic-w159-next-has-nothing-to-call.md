# KCS: W159 — `next` has nothing to call

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser say that my `next` or `nextto` cannot run?

## Why

`next` calls the same method in the next class of the object's class chain, and
`nextto CLASS` calls the one of a named class further on. When no class there
has the method, Tcl raises `no next method implementation` (or `constructor`,
`destructor`), and for `nextto` `method has no non-filter implementation by
"CLASS"`.

## Example that triggers it

```tcl
oo::class create A {
    method m {} { next }
}
[A new] m
```

## Fix

Remove the call, or name the missing superclass or mixin in the class.

## Where it does not fire

- The document makes no object of the class or of a class that inherits from
  it: a mixin's `next` may find a method in classes this file does not show.
- A class in the chain is not in the document, or gets methods that the
  document does not list.
- The call stands inside `if`, `catch` or another control structure.
- The method runs as a filter somewhere.

## How to suppress

Add `# noqa: W159` on the line **above** the command, or
`# tcl-lsp: disable=W159` at the top of the file.

## Related

- [KCS codes index](README.md)
- [W315 — class definition cannot run](kcs-diagnostic-w315-class-definition-cannot-run.md)
- [W308 — unknown TclOO method](kcs-diagnostic-w308-unknown-tcloo-method.md)
