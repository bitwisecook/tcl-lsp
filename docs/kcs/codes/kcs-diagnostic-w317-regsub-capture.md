# KCS: W317 — Unavailable replacement capture

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

Tcl expands a replacement reference such as `\1` to an empty string
when the capture group is missing or did not participate in the match.
This diagnostic identifies references that are always empty because
the group is absent or cannot participate.

## Example

```tcl
regsub {(a){0}(b)} b {before\1after}
```

The zero-count repetition prevents the first group from participating.
The result is `beforeafter`. Group 2 can capture `b`.

## Related

- [KCS codes index](README.md)
- [E208 — Invalid literal regular expression](kcs-diagnostic-e208-invalid-regular-expression.md)
