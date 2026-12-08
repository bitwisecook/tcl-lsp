# KCS: IRULE3103 — Why does the analyser suggest `HTTP::path` instead of splitting `HTTP::uri`?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, taint

## Profiles

default, dialect:irule

## Question

Why does the analyser flag a split, comparison or regex on the result of
`HTTP::uri`?

## Why

`HTTP::uri` includes the path and any query separator and query text.
A path rule that examines the whole target can accidentally depend on the
query. `HTTP::path` and `HTTP::query` read the components directly and
can return a normalised representation on supported releases.

## Symptoms

- An informational underline on the statement, with a message like
  "Splitting HTTP::uri on '?' to extract path or query; use HTTP::path
  and HTTP::query instead for clearer, more efficient URI decomposition."
- Comparison shapes get their own wording, for example "HTTP::uri used
  with string match on a path-like pattern; use HTTP::path instead for
  clearer intent and to avoid query-string interference."

## Example that triggers it

```tcl
when HTTP_REQUEST {
  set uri [HTTP::uri]
  set parts [split $uri "?"]
  if {[lindex $parts 0] eq "/admin"} {
    reject
  }
}
```

The analyser reports **`IRULE3103`** on the `split`.

## Fix

```tcl
when HTTP_REQUEST {
  if {[HTTP::path -normalized] eq "/admin"} {
    reject
  }
}
```

Ask for the component the rule uses. Apply `-normalized` when the routing
or access policy expects a canonical value.

## What it detects

The check recognises the common hand-decomposition shapes: splitting the
URI on `?` or `&`; `string match` with a path-like or query-like pattern;
`string first` looking for `?` or `&`; and the iRules word operators
`starts_with`, `ends_with`, `contains`, `matches_glob` and
`matches_regex`. It also recognises anchored path or query patterns in
boolean `regexp` calls and the one-argument form of `URI::query`.
For a pattern switch, every known arm must point to the same component.
In a BIG-IP config, a `class match … starts_with` can get path advice when
every record in the referenced internal string data group is a literal
path prefix. That advice applies to origin-form request targets.
Command resolution handles qualified names such as `::split`.

A named `URI::query` lookup returns one parameter value. On the measured
release it returns the first duplicate and uses an empty string for both
an absent key and an empty value. `HTTP::query` returns the entire query
text. If the original URI was saved before a setter, save any required
component alongside it so they describe the same request target. The same
applies to a saved `HTTP::path` passed to `URI::query`. Capture the query or
URI snapshot when the path is read so both values describe the same request state.
If a path can be captured at multiple sites, save the corresponding component
alongside the path getter on each possible route.
The analysis can highlight the saved path within a `list` when it can
resolve the built-in command and all other arguments are literal values.

`HTTP::path` excludes the original request query, including when used with
`-normalized`. Use `HTTP::query` for the full query, or pass `HTTP::uri`
to `URI::query` for a named parameter. Use matching `-normalized` options
when canonical data is intended. When a target BIG-IP release is known,
IRULE3103 checks that the release supports the options in the advice.
Keep the full URI when testing for an explicit trailing `?`. Both query
getters return an empty string for an absent query and for an explicitly
empty query.

## How to suppress

Add `# noqa: IRULE3103` on the line **above** the offending command.
`IRULE3103` is internal, so it has no per-code entry in the generated
editor settings list; to silence it more widely, use a
`# tcl-lsp: disable=IRULE3103` directive at the top of the file, or
`disabled = IRULE3103` under `[diagnostics]` in `.tcl-lsp.ini`. See
[how to turn a diagnostic off](../kcs-howto-suppress-diagnostics.md).

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [taint analysis](../../GLOSSARY.md#taint-analysis)
- Related codes: `IRULE3101`, `IRULE3102`
