# KCS: O100 — Propagate constant variables into expressions

> **Audience:** User
> **Type:** Optimisation

## Applies to

all-editors, optimisation, const-fold

## Profiles

standard, full

## Question

What does O100 rewrite, and when does it fire?

## Why

Replacing variable references with known constants lets later passes fold the expression entirely, removing runtime look-ups.

## Before

```tcl
set retries 1
incr retries
puts "$retries"
```

## After

```tcl
set retries 1
incr retries
puts 2
```

`incr` is not a load of `retries` — it names the cell it mutates — so there
is no literal for [O102](kcs-optimisation-o102-load-forwarding.md) to
forward. Constant propagation has nonetheless proved this read sees `2`, so
O100 inlines it. The now-dead `set` and `incr` go to
[O108](kcs-optimisation-o108-transitive-dead-code.md) /
[O109](kcs-optimisation-o109-dead-store.md) on the next pass, so the
`aggressive` profile's fixpoint reduces the snippet to `puts 2`.

## The other shapes O100 rewrites

The same proven constant is substituted into a `return $var`, into the
right-hand side of `set x [expr {…}]`, and into an `if` / `while` condition.
Forwarding a variable whose single reaching definition is *written out* as a
literal is a different rewrite —
[O102](kcs-optimisation-o102-load-forwarding.md). O100 covers the reads
whose value had to be proved rather than read off the source.

## A name a statement's own substitutions write

The `[…]` substitutions of an expression run in order, so a place they write
holds, after the statement, what the last write left there. With `x` at 1,
`set r [expr {$x + [incr x]}]` leaves `r` at 3 and `x` at 2, and O100 inlines
both into the reads after it:

```tcl
set x 1
set r [expr {$x + [incr x]}]
puts $r
puts $x
```

becomes `puts 3` and `puts 2`. The `$x` inside the statement is read before the
increment, so it is left alone
([O102](kcs-optimisation-o102-load-forwarding.md)), and the `set x 1` that feeds
it stays. A branch the expression never reaches writes nothing: after
`expr {0 && [incr x]}` the place still holds what it held.

This holds for an assignment of an expression, for an `expr` on its own, and for
an assignment of one command substitution on the expression engine's or a
registry-owned route (`set a [incr n]`, `set c [catch {…} m]`), whose quoted or
unbraced words substitute first. A statement that carries the expression in a `puts` or a
`return`, a condition, a nested write to a global, a command the file defines
and a nested command the analyser cannot evaluate leave the places they write
unknown after them, and nothing is inlined.

## Safety conditions

- Skipped when the variable is aliased (`global`, `variable`, `upvar`) or traced anywhere in its own procedure, or — for a top-level variable specifically — when *any* procedure in the file reassigns it via `global`. A top-level name already lives in the global frame, so a procedure elsewhere can rewrite it between the assignment and a later top-level use even though the top-level code itself never mentions `global`.
- Skipped when the constant value contains metacharacters that would change meaning in the target context.
- Skipped when the read has more than one reaching definition, or a barrier sits between the definition and the read.
- A parameter is a constant only where every caller passes the same value, read as Tcl passes it: `p "a\tb"` passes three characters, an escape the target's releases read apart (`p "\x41424344"` in a file that names no release) passes nothing known, the quotes of a nested `[p "ab"]` are no part of the value, and a call with an expanded `{*}` argument passes nothing known. A loop that may rewrite the parameter, including a `while` or `for` whose condition is a command substitution, leaves it no constant inside the loop or after it (#2386).
- A parameter takes no caller's value in a procedure no code in the program's files enters: one called only by its own recursion (direct or through other procedures), or only by a procedure nothing calls. Such a library's procedures are entered from the script that loads it (#2522).
- Skipped under Tcl 8.4–8.6, and in a file that names no release, when the
  rewrite would write a non-ASCII character into the source: those releases
  read a script in the system encoding, so the character can read back as
  other bytes than the program computed. Under Tcl 9.0 and 9.1, which read
  every script as UTF-8, the character is written. See
  [the optimiser feature](../features/kcs-feature-optimiser.md#non-ascii-values-and-the-script-encoding).
- Skipped in a file that names no release when a value comes from a backslash
  escape the releases read differently: `"\x41424344"` is one character to
  Tcl 8.4 and 8.5 and seven to 8.6 and later, and `"\400"` and `"\U0001F600"`
  differ the same way. An escape every release reads alike (`"\x41"`,
  `"\u41"`, `"\101"`) is a constant everywhere.

- A parameter takes its callers' value only where a host enumerated every file that can call the procedure: the editor's project, or several files named on one `tcl diag` command line. `tcl opt` and a file on its own seed nothing from callers, because any script that sources the file can call its procedures afterwards with other values (#2134).
  - This is a deliberate limit, and it costs folds on files that really are the whole program (`tclsh main.tcl`). `tcl opt`, `tcl minify`, the explorer and MCP have no way to say a file is the whole program, so they never seed: the optimiser samples keep `passthrough`'s `return $x`, which they used to fold to `return 42` from its one call.

## How to disable

Toggle the optimiser profile in your editor settings. See the [optimiser feature](../features/kcs-feature-optimiser.md) for profile options.

## Related

- [KCS codes index](README.md)
- [Optimiser feature](../features/kcs-feature-optimiser.md)
- [Constant folding](../../GLOSSARY.md#constant-folding)
- Related codes: `O101`, `O102`, `O105`, `O108`, `O109`
