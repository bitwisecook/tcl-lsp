# KCS: IRULE3102 — Why does the analyser warn about an HTTP getter without -normalized?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, taint

## Profiles

default, dialect:irule

## Question

Why does the analyser flag `HTTP::path`, `HTTP::uri`, or `HTTP::query` used without `-normalized`?

## Why

Non-normalised values allow URL evasion attacks using double-encoding, dot-dot sequences, or null bytes.

The option is available from BIG-IP 12.1.0. Match the representation your routing and access checks expect. Retain the original value where a log needs the request spelling. The analyser allows a raw getter used as the complete message of a local log. It also allows a procedure to assign the getter to a local scalar, pass the scalar as the complete message of one or more local logs, and finish with an empty `return`. The proof requires the procedure body to contain only those commands and the bindings to be known. Event variables can persist across a connection, so saving a getter in an event still draws the warning. The separate `IRULE3003` check continues to report tainted log messages. [F5 HTTP::uri](https://clouddocs.f5.com/api/irules/HTTP__uri.html) · [F5 HTTP::path](https://clouddocs.f5.com/api/irules/HTTP__path.html) · [F5 HTTP::query](https://clouddocs.f5.com/api/irules/HTTP__query.html)

## Symptoms

- A yellow squiggle appears under the getter call. The message identifies the
  original request representation and suggests `-normalized` when routing or
  access checks expect canonical request data.

## Example that triggers it

```tcl
if {[string match "*admin*" [HTTP::path]]} {
  reject
}
```

The analyser reports **`IRULE3102`** because `HTTP::path` is called without
`-normalized`. The check is registry-driven: it fires for any getter whose
command entry declares a `-normalized` option, which today is `HTTP::path`,
`HTTP::uri`, and `HTTP::query`.

## Fix

Add the `-normalized` flag:

```tcl
if {[string match "*admin*" [HTTP::path -normalized]]} {
  reject
}
```

## How to suppress

Add `# noqa: IRULE3102` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [taint analysis](../../GLOSSARY.md#taint-analysis)
- Related codes: `IRULE3101`
