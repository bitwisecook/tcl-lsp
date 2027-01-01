# KCS: O102 — Forward a variable's single reaching literal load

> **Audience:** User
> **Type:** Optimisation

## Applies to

all-editors, optimisation, const-fold

## Profiles

standard, full

## Question

What does O102 rewrite, and when does it fire?

## Why

When a variable has exactly one reaching definition and that
definition is a literal value, reading the variable is equivalent to
writing the literal directly — the read costs a variable lookup for
no benefit. Forwarding the literal removes that lookup and often
exposes further folding at the use site (a nested `[expr {...}]`
substitution that becomes foldable once its operand is a literal, for
example — see [O101](kcs-optimisation-o101-integer-expression-folding.md)
and [O129](kcs-optimisation-o129-builtin-command-substitution-folding.md)
for the folds this commonly feeds).

## Before

```tcl
set n 7
puts $n
```

## After

```tcl
set n 7
puts 7
```

The now-dead `set` goes to
[O109](kcs-optimisation-o109-dead-store.md) under the `full` profile.

## Safety conditions

O102 only forwards when the compiler can prove the substitution is
value-identical to the original read, in every one of these senses:

- The variable has a **single reaching definition** on every path
  to the read, and that definition is a literal (not a computed
  value). A definition that *computes* its value is not O102's to
  forward even when the result is knowable: `set a 1; incr a` leaves
  `a` provably `2`, and inlining that constant is
  [O100](kcs-optimisation-o100-constant-propagation.md)'s per-value
  form.
- The definition runs the builtin **`set`**. After `rename append set`, or
  beside a procedure called `set`, `set n 5` need not store `5`.
- The variable carries **no active variable trace**
  (`trace add variable`/`trace variable`, or the `remove`/`vdelete`
  spellings) anywhere in the module, and no dynamic
  (`trace add variable $name ...`) trace target — a trace handler can
  run arbitrary code on read, and a write-trace handler can rewrite
  the value actually stored, so neither the literal text nor the
  absence of an observable read can be trusted once a trace is
  possible.
- The variable is not **aliased** into another stack frame
  (`upvar`/`global`/`variable`) — a proc reached between the
  definition and the read could write it through the alias.
- The read is an **operand**, not a variable *name* argument. `incr a`,
  `append a x`, `info exists a` and `unset a` all read `a`, but they name
  the cell rather than substituting it, so there is no word to rewrite —
  splicing the literal over one destroys the statement. Those reads carry
  their own `UseKind::VariableName` in the def-use chains precisely so no
  forwarding pass can mistake them for operands.
- The statement that holds the read does not **write** the variable through
  a `[…]` substitution in one of its own words. In `foo $x [incr x] $x` the
  first `$x` is read before the increment and the last after it, so no word of
  that statement is forwarded the earlier value.
- The edit does not change how Tcl **dispatches `incr`**. In `plus n $d`
  (after `rename incr plus`) or `$cmd n $d`, writing the literal can let Tcl
  compile the call as a native increment, which overflows differently on
  Tcl 8.4 and 9.x. The head, name or amount is then left as written. An
  ordinary `incr n $d` is treated the same way.
- No statement between the definition and the read (within the same
  block) is a **barrier** (`eval`/`uplevel`/`interp eval`/…) or a call

  the compiler cannot prove pure — including any call to a
  user-defined proc, since an unrecognised command is treated
  conservatively as an unproven write.
- The taint above propagates **transitively**: a variable whose
  value is computed from an unsafe read (`set v [expr {$a * 2}]`
  where `a` is traced) is unsafe too, even though `v` itself carries
  no trace.

Where these conditions hold and the use is a bare `$var` / `${var}`
word in a command argument, O102 emits a precise, applicable fix
targeting just that word. A reference inside a `"..."` interpolated
string belongs to [O100](kcs-optimisation-o100-constant-propagation.md)
instead, and one nested inside an arbitrary command substitution falls
back to a hint-only suggestion covering the whole statement, with no
fix offered.

A hint-only O102 carries **no replacement text**: its span is the whole
consuming statement, so the literal would not be a valid replacement for it.
Both the language server and the compiler explorer report `hintOnly`
alongside the range, so no surface offers it as a one-click rewrite.

## How to disable

Toggle the optimiser profile in your editor settings. See the [optimiser feature](../features/kcs-feature-optimiser.md) for profile options.

## Related

- [KCS codes index](README.md)
- [Optimiser feature](../features/kcs-feature-optimiser.md)
- [Constant folding](../../GLOSSARY.md#constant-folding)
- Related codes: `O100`, `O101`, `O127`
