# KCS: W303 — Why should I review this regex repetition's matching cost?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn about a regular expression pattern?

## Why

An unbounded repetition can give the matcher multiple ways to consume the same text. The analyser can identify this structure in nested variable repeats, repeated alternatives, and adjacent unbounded repeats that admit the same character. In a repeated alternation, one longer alternative can also consume the same text as a sequence of complete shorter alternatives.

Matching cost depends on the subject, the target regex engine, and how the command uses captures or backreferences. A search can finish during the initial scan, while another search reaches match-extent or capture processing. W303 identifies the repetition to review.

## Symptoms

- The editor highlights the nested quantifiers, the repeated alternatives, or the quantifier that introduces a second overlapping repetition.

## Example that triggers it

```tcl
regexp {(a+)+} $input
```

The analyser highlights the two quantifiers with **`W303`**.

## Fix

```tcl
regexp {a+} $input
```

For this boolean match, a single repetition gives the same result. If other code reads the capture, check which text it expects before rewriting the pattern.

## How to suppress

Add `# noqa: W303` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W306`, `W100`
