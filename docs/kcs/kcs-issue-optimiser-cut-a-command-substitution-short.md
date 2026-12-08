# KCS: The optimiser cut a command substitution short inside a string

> **Audience:** User
> **Type:** Issue

## Applies to

all-editors, tcl-lsp-cli, optimisation, const-fold, lexing

## Question

Why did `tcl opt` (or the editor's O129 quick fix) turn
`puts "x[string length {a]b}]y"` into `puts "x1b}]y"`?

## Symptoms

- An O129 rewrite, **Fold constant builtin command substitution in
  interpolation**, changes what a script prints. The original prints `x3y`,
  and the rewritten script prints `x1b}]y`.
- The command substitution contains a `]` inside braces, quotes, or after a
  backslash.
- A whole-word form such as `puts [string match -nocase {a]€} {€a}]` is
  rewritten into a script that `tclsh` cannot parse.

## Answer

Releases before the fix for
[#2425](https://github.com/bitwisecook/tcl-lsp/issues/2425) found the end of
a `[…]` by counting brackets alone. A `]` inside `{…}` ended the command
early, so the optimiser folded the truncated command and left the rest of the
word behind.

The optimiser now reads each command substitution from the lexer's own word
parts, the same parts the compiler uses. A `]` inside braces, quotes, or a
comment no longer ends the substitution. The optimiser also declines an
embedded fold in these cases:

1. Replacing the substitution would change a variable reference. For
   example, `$`, `$:`, or `$a:` would join the folded text to make a new
   variable name.
2. An escape just before the substitution would read the folded text as
   part of itself.
3. The folded value holds `$`, `[`, `]`, `\`, or `"`.

To check a script, run `tcl opt --profile full --dialect tcl8.6` on it and
compare `tclsh` output before and after. The regression test
`opt_preserves_command_substitution_boundaries_in_interpolation` in
`rust/tcl-cli/tests/value_transfers_cli.rs` does this for Tcl 8.4 to 9.1.

The raw evidence for the fix is in `notes/2425` on the
`codex/audit-checkpoint-166b8926` branch. It includes the red and green
runs, and 72 original-versus-optimised runs on six Tcl builds.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
- [O129](codes/kcs-optimisation-o129-builtin-command-substitution-folding.md)
