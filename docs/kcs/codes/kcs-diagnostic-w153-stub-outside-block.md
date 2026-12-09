# KCS: W153 — Stub declaration outside a stubs block

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser warn on my `# tcl-lsp: stub` line, and why is the
command it declares still unknown?

## Why

An inline stub declares a command only inside a stubs block, between a
`# tcl-lsp: stubs-begin` line and a `# tcl-lsp: stubs-end` line. A
`# tcl-lsp: stub` line anywhere else declares nothing. `W153` marks that line,
so the `W123 Unknown command` on a call to the command has a visible cause.

## Symptoms

- A warning over the `# tcl-lsp: stub …` comment line.
- `W123` on calls to the command the line names.

## Example that triggers it

```tcl
# tcl-lsp: stub db_eval {sql script:body}
proc p {} {
    db_eval {select 1} {puts row}
}
```

The same holds for `# tcl-lsp: stub expr-func …` and
`# tcl-lsp: stub expr-op …` lines.

## Fix

Put the declaration inside a stubs block:

```tcl
# tcl-lsp: stubs-begin
# tcl-lsp: stub db_eval {sql script:body}
# tcl-lsp: stubs-end
```

## Where it does not fire

A comment without the `tcl-lsp:` prefix, such as `# stub db_eval {sql}`, is an
ordinary comment. A line that is not a declaration the stub grammar accepts,
and text inside a braced value such as `set help {…}`, are not checked. A
script argument is checked whether a built-in command or one of the document's
own stubs (`script:body`) declares it.

## How to suppress

Add `# noqa: W153` on the line **above** the stub line, or move the line into
a stubs block.

## Related

- [KCS codes index](README.md)
- [How to annotate commands with stubs](../kcs-howto-annotate-commands-with-stubs.md)
- Related codes: `W123` (unknown command), `W116` (stub shadows a built-in
  command).
