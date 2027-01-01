# KCS: W234 — prefix operator before a string

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser say that the operand of `!` raises an error?

## Why

`!`, `not`, `-`, `+` and `~` need a number. `!` and `not` also take a boolean
such as `true`. Any other string raises `can't use non-numeric string as operand
of "!"`.

The usual cause is a missing pair of parentheses. A prefix operator applies
before every comparison, so `! [HTTP::uri] contains "/admin"` means
`(! [HTTP::uri]) contains "/admin"`. The iRule stops with the error at that line.

## Example that triggers it

```tcl
when HTTP_REQUEST {
    if {! [HTTP::uri] contains "/admin"} {
        pool public
    }
}
```

## Fix

Put the comparison in parentheses:

```tcl
when HTTP_REQUEST {
    if {!([HTTP::uri] contains "/admin")} {
        pool public
    }
}
```

## Where it does not fire

- For a variable or a command whose value may be a number. `[HTTP::host]` is one
  such command.
- For a quoted string that substitutes something, such as `"$name"`.
- For an expression that isn't in braces.
- After a constant that can keep the operand from being evaluated, as in
  `0 && !"abc"`.

The commands it reports are those whose value always starts with a fixed
character that no number has, such as the `/` of `HTTP::uri` and `HTTP::path`.

## How to suppress

Add `# noqa: W234` on the line **above** the command, or
`# tcl-lsp: disable=W234` at the top of the file.

## Related

- [KCS codes index](README.md)
- [W110 — use eq/ne for strings](kcs-diagnostic-w110-use-eq-ne-for-strings.md)
- [W233 — divide or modulo by zero](kcs-diagnostic-w233-divide-by-zero.md)
