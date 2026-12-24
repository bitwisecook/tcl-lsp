# KCS: W316 — Address and hostname regex syntax

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

A bare dot is a wildcard in a Tcl regular expression. An IPv4 or
hostname pattern that uses a bare dot where it expects a separator can therefore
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

## Hostnames in iRules

A pattern seldom shows by itself that it means a hostname. The analyser checks
hostname separators only when the matched value is known to be one:

- the result of `HTTP::host`, `HTTP::header Host`, `HTTP::header value Host` or
  `URI::host`;
- such a value after `string tolower`, `string toupper`, or `string trim`,
  `trimleft` or `trimright` with no character list;
- a variable that holds such a value on every path to the match.

The match is a `matches_regex` operand or a `regexp` call that reports whether
the pattern matched.

In `HTTP_REQUEST` the `Host` value came from the client. It can hold a port,
IPv6 brackets and a trailing dot, so the analyser also reads a pattern that ends
in a port, such as `:8080$` or `(?::[0-9]{1,5})?$`.

```tcl
when HTTP_REQUEST {
    if {[HTTP::host] matches_regex {^api.example\.com$}} { pool api }
}
```

W316 highlights the dot after `api`.

For a GTM rule on BIG-IP 21.1.0.1, the results of `DNS::question name` in
`DNS_REQUEST`, and of `DNS::rrname` in `DNS_REQUEST` and `LB_SELECTED`, are
hostnames too.

## Related

- [KCS codes index](README.md)
- [E208 — Invalid literal regular expression](kcs-diagnostic-e208-invalid-regular-expression.md)
