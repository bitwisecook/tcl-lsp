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

- For a variable or a command whose value may be a number. `[HTTP::host]` may be
  `10`, and `[IP::server_addr]` is `0` before the server-side connection exists.
- For a quoted string that substitutes something, such as `"$name"`.
- For a boolean word after `-`, `+` or `~`, as in `-"no"`, or a string with the
  shape of a hexadecimal fraction, as in `~"0x1p"`. Tcl refuses these too.
- For an expression that isn't in braces.
- After a constant that can keep the operand from being evaluated, as in
  `0 && !"abc"`.

The commands it reports are those whose documentation rules out a number: paths
and URIs (`HTTP::uri`, `HTTP::path`), the client's address (`IP::client_addr`),
commands that answer with one of a few fixed words (`ASM::status`,
`AAA::auth_result`), PEM text (`X509::whole`), `pwd`, and the channel names from
`open` and `socket`.

## How to suppress

Add `# noqa: W234` on the line **above** the command, or
`# tcl-lsp: disable=W234` at the top of the file.

## Related

- [KCS codes index](README.md)
- [W110 — use eq/ne for strings](kcs-diagnostic-w110-use-eq-ne-for-strings.md)
- [W233 — divide or modulo by zero](kcs-diagnostic-w233-divide-by-zero.md)
