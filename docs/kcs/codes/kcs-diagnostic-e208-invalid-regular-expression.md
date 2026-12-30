# KCS: E208 — Invalid literal regular expression

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

Tcl and F5 iRules

## Why

A literal regular expression cannot be compiled with the options used at
this call. The message includes the Tcl regex error. The highlight points
to the relevant expression fragment, such as the opening delimiter of an
unclosed group or the digits of an out-of-range repetition count.

This check applies to `regexp`, `regsub`, `lsearch -regexp`,
`switch -regexp`, and iRules `matches_regex`. A malformed expression
evaluated by `matches_regex` on BIG-IP 21.1.0.1 returns false. Tcl regex
commands can raise an error when asked to compile a malformed pattern.

It also applies to the expected values of a tcltest `test` with
`-match regexp` (`-result`, `-output`, `-errorOutput`). tcltest compiles them
after the body has run, and a malformed one always fails the test.

## Example

```tcl
regexp {item-[0-9]{256}} $value
```

Tcl bounds must be between 0 and 255. Check the intended match and change
the repetition or split a larger fixed repetition into smaller parts.

## Related

- [KCS codes index](README.md)
- [Diagnostics](../features/kcs-feature-diagnostics.md)
