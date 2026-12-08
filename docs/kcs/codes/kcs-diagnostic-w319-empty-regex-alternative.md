# KCS: W319 — Empty regex alternative

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

An alternation can include a branch that consumes zero characters.
A leading, trailing, or repeated `|` introduces such a branch.
An accidental empty branch can make an unanchored search match every input.

## Example

```tcl
regexp {alpha|beta|} $subject
```

Remove the trailing `|` if the search should require either word.
If the group is intentionally optional, a quantifier such as
`(?:alpha|beta)?` expresses that directly.

## Related

- [KCS codes index](README.md)
- [W318 — Contradictory regex assertion](kcs-diagnostic-w318-regex-assertion.md)
