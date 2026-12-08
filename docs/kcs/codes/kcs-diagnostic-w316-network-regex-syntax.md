# KCS: W316 — Address and hostname regex syntax

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

A bare dot is a wildcard in a Tcl regular expression. An IPv4 or hostname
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
the IPv6 character class. In iRules the analyser also recognises a literal
`Host` header read and follows hostname values through local copies,
case folding, and default whitespace trimming.

A condition consisting of a read-only `regexp` call or its negation can use
the same proof. It also covers a braced compound condition whose reachable
operands leave the local hostname value and command binding stable. The
diagnostic highlights each pattern separator, including when the subject uses
default trimming or case folding.

W316 also uses the hostname value at the read when a regexp in a braced
condition runs before a later literal assignment to the same scalar.

In `HTTP_REQUEST`, `HTTP::host`, `HTTP::header Host` and `HTTP::header value Host`
can preserve the port, IPv6 brackets, and trailing hostname dot. W316 checks
the host portion of a pattern with whole-value anchors and a bounded decimal
port. The port can be required or in a final optional group such as
`(?::[0-9]{1,5})?`. W316
highlights the unescaped dots or the IPv6 bracket class at their original
source positions. The IPv6 check uses the bracket expression's decoded
literal members, including escaped colons. [BIG-IP authority measurements](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-analysis-probes/docs/design/f5/bigip-21-follow-up-results.md#http-3--authority-and-duplicate-headers)

For an HTTP request authority, W316 also highlights the wildcard after
`test` in `^api\.example\.test.:8080$`. Write `^api\.example\.test\.:8080$`
to require a literal trailing dot before the port.

In `^api\.example\.test.?$`, the optional wildcard accepts `api.example.testx`
as well as `api.example.test.`. For a proven HTTP request authority, W316
highlights the wildcard dot, including the grouped spelling `(?:.)?`. Write
`^api\.example\.test\.?$` when the optional character should be a literal dot.

For a `gtm rule` targeting BIG-IP 21.1.0.1, the analyser also follows the
query name returned by `DNS::question name` in `DNS_REQUEST` and `DNS::rrname`
in `DNS_REQUEST` or `LB_SELECTED`. It highlights the pattern separators in
direct `matches_regex` expressions and `regexp` calls, including when a local
variable supplies the query name. [GTM appliance observations](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-analysis-probes/docs/design/f5/bigip-21-follow-up-results.md#scope-1-addendum--gtm-vocabulary-on-a-real-gtm-listener-slot-1)

## Related

- [KCS codes index](README.md)
- [E208 — Invalid literal regular expression](kcs-diagnostic-e208-invalid-regular-expression.md)
