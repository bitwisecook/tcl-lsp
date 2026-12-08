# KCS: W320 — Shadowed switch regex pattern

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

A `switch -regexp` chooses the first matching pattern. If earlier
patterns cover every subject that could match a later pattern, that
later pattern cannot select its own arm. A preceding arm ending with
the body marker `-` can still fall through to a later body.

## Example

```tcl
switch -regexp $subject {
    {^api} {puts prefix}
    {^api/status$} {puts status}
}
```

The anchored prefix covers every subject that matches the second
pattern. Place the more specific case first if it should handle that
subject. The diagnostic analyses fixed, case-sensitive ASCII
alternatives and respects absolute anchors and unanchored search.

## Related

- [KCS codes index](README.md)
- [W318 — Contradictory regex assertion](kcs-diagnostic-w318-regex-assertion.md)
