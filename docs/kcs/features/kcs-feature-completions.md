# KCS: feature — Completions

> **Audience:** User
> **Type:** Functionality

## Summary

Context-aware completions for commands, subcommands, variables, switches, and procs.

## Applies to

all-editors, MCP, analyser

## How to use

- **Editor**: Triggered automatically as you type or with Ctrl+Space.
- **MCP**: `complete` tool — pass source and cursor position.
- **Settings**: Toggle with `tclLsp.features.completion`.

## Operational context

The completion provider offers context-sensitive suggestions based on the cursor position: command names, subcommands after a known command, variable names after `$`, proc arguments, switch flags, and package names after `package require`.

When what you have typed matches nothing by prefix and is at least two
characters long, the provider falls back to fuzzy matching, so a small typo
still finds the intended name: `lsaerch` offers `lsearch`, `string lenght`
offers `length`, `lsort -ncoase` offers `-nocase`, and `$bnaana` offers
`$banana`. Choosing a fuzzy suggestion replaces the typo. Prefix matches are
never mixed with fuzzy ones — a fragment that matches something today keeps
exactly today's list.

### After `info object isa`

`info object isa ` offers its categories: `class`, `metaclass`, `mixin`,
`object` and `typeof`.

### After a `TclOO` receiver

A `$obj ` completion offers the receiver class's *instance* members and a
`ClassName ` completion offers the class object's own members — two separate
tables, exactly as the interpreter keeps them. Which of them a member word
touches follows the wrapper it was written under: an unwrapped (or
`private`-scoped) `method` / `export` / `unexport` / `filter` / `deletemethod`
acts on the instance side, the same word under `self` acts on the class-object
side, and neither reaches across.

That siding matters in both directions.  A `self unexport m` does not stop
`$obj m` being offered, and a `self unexport m` written in one file does stop
`ClassName m` being offered in another.

The receiver word resolves the way Tcl resolves any command word — the
namespace in effect where it is written, then the global one, then through
`namespace import` — so `namespace eval ::a { C cm }` reaches `::a::C` even
when the class is declared in another file, an inner `::a::C` shadows a global
`::C`, and an import that has not run at that point binds nothing.

A member a later word in the same body deletes is not offered; one a
`renamemethod` moves is offered under its **new** name, carrying the source's
body and visibility.  A body real Tcl would reject outright still completes
normally — the partial class is kept for exactly that reason — but the
offending word carries a
[`W315`](../codes/kcs-diagnostic-w315-class-definition-cannot-run.md).

### Inside an `expr` expression

Where the cursor sits in an expression, the `expr` math functions are offered
under their bare names, ranked first because they are what you can actually
call there:

```tcl
set a [expr {si     ;# offers sin, sinh
if {ma              ;# offers max, min-style names too
```

This covers every expression argument, not just `expr` — an `if` or `while`
condition and a `for` loop test all count, because the command registry is what
says which argument of which command is an expression.

The list follows your chosen Tcl version: `max` needs Tcl 8.5 or later,
`isnan` needs 9.0, and `gamma` needs 9.1. Typing the same prefix outside an
expression offers no math functions at all, because Tcl cannot call them
there.

### Wherever a command is written

A command completes its subcommands as it does at the start of a line wherever
Tcl actually runs it: after a `;`, in a body on one line, and inside `[…]`. With the cursor
after the partial subcommand word:

```tcl
set a 1; string le                  ;# offers length
if {$x} {string le}                 ;# offers length
proc p {} { set c [string le] }     ;# offers length
foreach x $xs { set t [clock s] }   ;# offers scan, seconds
set v $cache([string le])           ;# offers length
```

That covers:

- the top level, iRules `when` bodies, and procedure bodies, including a
  procedure defined in a namespace or inside another procedure
- control-flow, `catch`, `switch`, `namespace eval`, `apply`, `uplevel` and
  `eval` bodies, and `TclOO` method bodies
- braced expressions, such as an `if` condition or an `expr` argument
- array indices, including a quoted or nested index and one you have not
  closed yet (`$cache([string le`), inside an expression too. Until you close
  it, only the line with the `$` counts.

Text Tcl never evaluates is not treated as a call: a braced value
(`set s {set c [string le]}`), a braced operand in an expression and an escaped
`\[` never offer the subcommands.

The subcommands are withheld where your own command may answer instead. If any
namespace in the file defines a `string` procedure, `apply` and `uplevel`
bodies do not offer the built-in `string` subcommands, because those bodies can
run in another namespace.

A command whose script or name is computed, such as `uplevel 1 $body`, does not
withhold the subcommands elsewhere in the file.

A procedure defined inside a method does not offer the subcommands inside a
substitution. It runs in the namespace of whichever object called the method,
which the source does not name. `eval` offers them only in a braced script that
is its first word. An iRule that uses `eval`, or another command that runs a
script at run time, offers them only at the start of a line.

## Failure modes

- Missing completions after registry or parser changes.
- Wrong context detection (e.g. offering commands where variables are expected).

## Example

![completion list triggered on partial command](../../screenshots/03-completions.png)

## Discoverability

- [KCS feature index](README.md)
- [LSP feature providers](../../../docs/design/contracts/lsp-feature-providers.md)
