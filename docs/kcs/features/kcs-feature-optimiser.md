# KCS: feature — Optimiser

> **Audience:** User
> **Type:** Functionality

## Summary

Finds optimisation opportunities in Tcl/iRules code and produces rewritten source.

## Applies to

all-editors, Copilot Chat, MCP, Claude skill, optimisation

## Availability

| Context | How |
|---------|-----|
| VS Code command | `Tcl: Apply All Optimisations` (Ctrl+Alt+O), `Tcl: Show Optimisation Suggestions` |
| VS Code chat | `@irule /optimise`, `@tcl /optimise` |
| Any LSP editor | Code actions (lightbulb) on O-code diagnostics |
| MCP | `optimize` tool |
| Claude Code | `/irule-optimise`, `/tcl-optimise` |
| CLI | `tcl opt <file>` |

## How to use

- **Editor**: Optimiser suggestions appear as hint-level diagnostics (O-codes). Use the lightbulb or `Tcl: Apply All Optimisations` to apply them. Toggle with `Tcl: Toggle Optimiser Suggestions` or `tclLsp.optimiser.enabled`.
- **MCP**: `optimize` tool returns suggestions and rewritten source.
- **Claude Code**: `/irule-optimise` or `/tcl-optimise` applies suggestions with explanations.
- **CLI dialect**: `tcl opt` proves each rewrite under `--dialect`, else the dialect the file's content or name gives away. A file that gives none away is proven under the release-less `tcl` profile, which folds only what every release from Tcl 8.4 to 9.1 reads alike. Before this, such a file was proven under `tcl8.6`, so `tcl opt` now makes fewer rewrites there. Pass `--dialect tcl8.6` to fold as 8.6 reads the file.

## Operational context

The optimiser analyses compiled IR to find patterns that can be rewritten for better performance: string map vs regexp, lindex vs lrange, braced expressions, static string concatenation, and more. Each suggestion has an O-code and includes the rewritten source.

### O105 — Constant var-ref propagation and string interpolation

O105 propagates values that [constant propagation](../../GLOSSARY.md#sccp) has resolved into `$var` references in command arguments and string interpolations. When a variable is assigned a constant value (`set x 42`) and subsequently used (`puts $x`), O105 replaces `$x` with the literal `42`. This works in both bare-word positions and inside double-quoted strings.

**Safety constraints:**
- String interpolation propagation is restricted to constants defined in the **same [basic block](../../GLOSSARY.md#basic-block)**, with no intervening call or barrier that could mutate the variable through `upvar` or an exception side effect.
- Values containing unsafe characters (metacharacters that could change interpretation in the target context) are not propagated.
- O105 also covers global value numbering and common-subexpression
  elimination (redundant computation elimination).

### O126 — Unused variable removal

O126 removes `set` statements for variables that are never read anywhere in the function. Unlike O109 (dead stores — overwritten before read), O126 targets entirely unused variables. Skipped at top-level to avoid changing observable script results. In an iRule the variable stays, with a comment, unless `tcl opt --all-irules` supplies [every iRule](../codes/kcs-optimisation-o126-unused-variable-removal.md#in-an-irule). See [Unused Variable Detection](kcs-feature-unused-variables.md).

### Non-ASCII values and the script encoding

Tcl 8.4 to 8.6 read a script file in the system encoding, which follows the
locale; Tcl 9 reads it as UTF-8. Under `iso8859-1`,
`set s [format %c 233]; puts $s` prints the byte E9, while `puts é` written
in the file prints C3 A9. A constant-folding rewrite that would write a
non-ASCII character is therefore dropped, with the rewrites grouped with it,
under an 8.x release and in a file that names no release. Under 9.0 and 9.1
it is kept, and a command such as `string range "\u00e9x" 0 0` folds to
`é`. Declare the encoding (`--source-encoding`, `tclLsp.sourceEncoding`) and
it is kept under every release, for the characters that encoding holds. See
[How do I tell tcl-lsp which encoding my Tcl reads scripts in?](../kcs-howto-declare-the-script-encoding.md)

A file that names no release may run under any of Tcl 8.4 to 9.1, which do
not all read backslash escapes alike: `"\x41424344"` is one character to 8.4
and 8.5 and seven from 8.6. Such a word has no single value there, so nothing
folds from it; under a named release it folds as that release reads it.

## Failure modes

- Optimisation produces semantically different code.
- O-code suppression not respected.
- A script that ends inside a brace, bracket or quote gets no rewrite, because Tcl stops there and a rewrite could balance it. `tcl opt` prints it unchanged and says so on stderr.

## Screenshots

- `22-optimiser` — optimiser suggestions in the editor

![optimiser suggestions in the editor](../../screenshots/22-optimiser.png)

## Discoverability

- [KCS feature index](README.md)
- [Code actions](kcs-feature-code-actions.md)
