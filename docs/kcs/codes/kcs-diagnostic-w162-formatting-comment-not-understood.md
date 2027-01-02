# KCS: W162 — formatting comment not understood

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, lexing

## Profiles

default

## Question

Why does the analyser warn about my `# tcl-lsp: format` comment?

## Why

Such a comment sets options of the formatter. The formatter leaves out what it
can't follow and uses the rest, so a typing mistake would go unseen. W162 marks:

- an entry that isn't `name=value`, or names no formatting option;
- a value that the option doesn't take;
- `lineEnding` or `ensureFinalNewline` in a `format-begin`, as they count for a
  whole file;
- a `format` behind the first command;
- a `format-begin` or a `format-end` without the other in the same script.

## Example that triggers it

```tcl
# tcl-lsp: format indentSize=two
puts hello
```

## Fix

Write a value that the message names:

```tcl
# tcl-lsp: format indentSize=2
puts hello
```

## How to suppress

Add `# noqa: W162` on the line **above** the comment, or
`# tcl-lsp: disable=W162` at the top of the file.

## Related

- [KCS codes index](README.md)
- [Formatting](../features/kcs-feature-formatting.md)
