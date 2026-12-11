# KCS: E102 — Why does the analyser flag an unmatched closing brace?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, lexing

## Profiles

default

## Question

Why do I see a red squiggle on a `}` that does not have a matching `{`?

## Why

A stray closing brace indicates a structural mismatch in the script. It typically means an extra brace was left behind after refactoring.

Outside a braced word, Tcl treats `}` as an ordinary character, so the analyser reports it only where the call fails in tclsh (8.4–9.1):

- in the command word (a `}` on its own line is `invalid command name "}"`);
- in a call that has more arguments than its command accepts (`proc f {} {…} }` fails with `wrong # args`).

In any other argument the `}` is literal text and nothing is reported: `puts a}` prints `a}`.

## Symptoms

- A red squiggle appears under the stray `}`, with the message "Unmatched '}' — missing opening '{'?".

## Example that triggers it

```tcl
puts "hello"
}
```

The analyser reports **`E102`** on the unmatched `}` on the second line.

A `}` does not need a line to itself to be flagged. It is just as stray in the
middle of a command word:

```tcl
foo}bar
```

The analyser reports **`E102`** on the `}` inside `foo}bar`.

## Fix

Remove the stray `}` so that every opening brace has exactly one matching
close. When the `}` sits alone on its own line, the quick fix removes the
whole line; a `}` embedded in a larger word has no automatic fix — remove or
correct it by hand.

## How to suppress

`E102` is an internal parse error: it has no per-code entry in the
generated editor settings list. Silence it for one file with a
`# tcl-lsp: disable=E102` directive at the top of the file, or for a
whole project with `disabled = E102` under `[diagnostics]` in
`.tcl-lsp.ini`. See
[how to turn a diagnostic off](../kcs-howto-suppress-diagnostics.md).

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [lexing](../../GLOSSARY.md#lexing)
- Related codes: `E100`, `E103`
