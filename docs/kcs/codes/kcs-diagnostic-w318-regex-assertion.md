# KCS: W318 — Contradictory regex assertion

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default, dialect:irule

## Why

A start-of-string assertion can only succeed before the first character.
An end-of-string assertion can only succeed after the last character.
If a pattern requires a character before its start anchor or after its
end anchor, that branch cannot match. Adjacent word-boundary assertions
can also require incompatible positions, as in `\y\Y`.

## Example

```tcl
regexp {alpha^|beta$} $subject
```

The first branch contains a start anchor after five mandatory characters.
Move it before `alpha` if the branch should match at the start. With line
anchoring enabled, `^` and `$` can also match at interior newlines.
An adjacent character class that excludes newlines can make those
positions impossible too.
The absolute anchors `\A` and `\Z` keep their string-boundary meaning.

## Related

- [KCS codes index](README.md)
- [W319 — Empty regex alternative](kcs-diagnostic-w319-empty-regex-alternative.md)
