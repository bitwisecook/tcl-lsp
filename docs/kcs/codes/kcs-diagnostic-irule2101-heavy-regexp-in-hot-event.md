# KCS: IRULE2101 — Why review a regex in a high-frequency event?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Question

Why does the analyser highlight this regular expression in an iRules event?

## Why

Regex work can accumulate in an event such as `HTTP_REQUEST`. The analyser inspects the parsed pattern for expensive constructs and for simple literal checks that have a direct iRules string operator.

## Symptoms

- The editor highlights the relevant pattern and identifies the high-frequency event.

## Example that triggers it

```tcl
when HTTP_REQUEST {
  if {[HTTP::path -normalized] matches_regex {^/api/}} {
    pool api_pool
  }
}
```

The analyser reports **`IRULE2101`** for this literal prefix check. When the
parsed regex proves the exact string operation, the quick fix replaces only
`matches_regex` and its pattern.

## Fix

The parsed anchors determine the equivalent operator for a case-sensitive
literal pattern.

- `^/api/` becomes `starts_with {/api/}`.
- `/health$` becomes `ends_with {/health}`.
- `/api/` becomes `contains {/api/}`.
- `^api\.example\.com$` becomes `equals {api.example.com}`.
- `^(?:ab){2}c$` becomes `equals {ababc}`.

The quick fix requires one fixed string comparison that covers the entire
pattern. For example, `^/api/health$|^/api/` also becomes `starts_with {/api/}`.
The parser can expand exact repetitions and nested alternatives within
its analysis budget. For example, `^/api/|^/api/(?:health|metrics)$`
also becomes `starts_with {/api/}`.
Case folding, line anchors, distinct alternatives and dynamic patterns can
prevent that proof. An unescaped dot is a wildcard, so it also prevents the
rewrite.

For example, this boolean prefix check can use the prefix operator directly.

```tcl
when HTTP_REQUEST {
  if {[HTTP::path -normalized] starts_with "/api/"} {
    pool api_pool
  }
}
```

## How to suppress

Add `# noqa: IRULE2101` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [F5 iRules string operators](https://clouddocs.f5.com/api/irules/Operators.html)
- Related codes: `IRULE2001`, `IRULE2002`
