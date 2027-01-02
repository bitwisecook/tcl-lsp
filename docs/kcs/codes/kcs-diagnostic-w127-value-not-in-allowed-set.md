# KCS: W127 — Why does the analyser flag a value that is not in the command's allowed set?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn that the value I passed is not one of the command's accepted values?

## Why

Some command arguments accept only a fixed, closed set of literals. For example, the bareword `HTTP::version` setter accepts only the HTTP/1.x versions `0.9`, `1.0`, and `1.1`. A literal outside that set is almost always a mistake — it will not behave as intended at runtime.

The check only fires for arguments whose value set is declared *exhaustive*. It is skipped for dynamic values (`$var`, `[cmd]`) and for option flags, so forms that intentionally take a raw value (e.g. `HTTP::version -string <raw>`) are never flagged.

## Symptoms

- A yellow squiggle under the argument, with the message "Invalid value '2.0'
  for 'HTTP::version'; expected one of: 0.9, 1.0, 1.1; did you mean '1.0'?" —
  the "did you mean" tail appears only when a close match exists.

## Example that triggers it

```tcl
when HTTP_RESPONSE priority 5 {
    HTTP::version "2.0"
}
```

The analyser reports **`W127`** on `"2.0"`: HTTP/2 is the separate `HTTP2::` command namespace, not a value of `HTTP::version`.

## Fix

```tcl
when HTTP_RESPONSE priority 5 {
    HTTP::version "1.1"
}
```

Use one of the accepted values, or — when you genuinely need to set a non-standard raw version — the `-string` form, which is not constrained:

```tcl
HTTP::version -string "1.2"
```

## `oo::configurable` properties (Tcl 9.0+)

The same code reports an unknown `-option` passed to `configure` on an object
of an `oo::configurable` class: the allowed set is the properties the class
and its ancestors declare.

```tcl
oo::configurable create T {
    property size
    method configure args { return own }
}
set o [T new]
$o configure -zz 1   ;# W127: Unknown property '-zz' for class '::T'; must be -size
```

A `configure` method written on the class, a subclass, or a configurable
superclass does not stop the check. `oo::configurable` supplies `configure`
through a mixin it installs on every class it creates, and that mixin runs
before the class's own methods, so tclsh 9.0 and 9.1 still answer `bad
property "-zz": must be -size`. The check stays quiet when a `configure` can
run first: one supplied by a `mixin` or `mixin -prepend`, or any `configure`
once the class's mixin slot has been rewritten (`mixin N` replaces the
generated mixin and `mixin -clear` removes it). `mixin -append` adds after the
generated mixin, so the check stays on for that class.

## A command of your own with the name of a built-in

A namespace may have its own command, such as `::ws::close`, that takes other
values. The check leaves it alone where the same file or another file of the
workspace defines it. On the command line, give `tcl diag` the other file as
well (`tcl diag main.tcl ws.tcl`), or mark the command with a stub:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub close {sock code}
# tcl-lsp: stubs-end
```

The declaration itself then draws W116, once, because it shadows the built-in.

## How to suppress

Add `# noqa: W127` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W126`, `W141`, `W001`
