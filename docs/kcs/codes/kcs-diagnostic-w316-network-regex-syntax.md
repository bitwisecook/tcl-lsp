# KCS: W316 — Address regex syntax

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

A bare dot is a wildcard in a Tcl regular expression. An IPv4
pattern that uses a bare dot where it expects a separator can therefore
accept a different character at that position. Write the separator as
`\.` in a braced Tcl pattern.

Square brackets delimit a character class. A bracket expression with an
IPv6 address inside it can match one member of that class. To match
literal square brackets around an address, escape both bracket characters.

## Example

```tcl
regexp {^192\.0.2\.1$} $address
regexp {^[2001:db8::1]$} $authority
```

The first pattern highlights its one unescaped dot. The second highlights
the IPv6 character class.

## Limits

W316 reads addresses only. It does not check hostname patterns, or follow the
value that the pattern is matched against.

## Related

- [KCS codes index](README.md)
- [E208 — Invalid literal regular expression](kcs-diagnostic-e208-invalid-regular-expression.md)
