# KCS: O125 — Sink assignments into the deepest decision block

> **Audience:** User
> **Type:** Optimisation

## Applies to

all-editors, optimisation, code-sinking

## Profiles

full

## Question

What does O125 rewrite, and when does it fire?

## Why

Moving an assignment into the branch that uses it means the hot path skips work it does not need. This reduces runtime cost when the variable is only consumed in a cold branch.

## Before

```tcl
set msg "error"
if {$ok} { return } else { log $msg }
```

## After

```tcl
if {$ok} { return } else { set msg "error"; log $msg }
```

## Safety conditions

- Skipped when the assignment has [side effects](../../GLOSSARY.md#side-effects) that must execute unconditionally.
- Skipped when working out the value may raise an error, because the error would be lost when the branch does not run: a division, arithmetic on a value not known to be a number, or a variable that may be unset.
- Skipped when `set` may be another command, for example after `rename`.
- Skipped when anything outside the branch, or earlier in it, may read the assigned value. This includes a read by name inside a command substitution (`while {[incr n] < 44} …`, `set y [set n]`), a read after the loop or `catch` that holds the assignment, and a read in the next iteration of that loop.
- Skipped for an array element when any part of the array is read outside the branch.
- Skipped when a [barrier](../../GLOSSARY.md#barrier) between the original position and the sink target could observe the variable.
- Skipped when something besides this code's own reads can see the variable: a `global`, `variable` or `upvar` alias, a `trace`, a procedure the code hands the name to (`[show x]` where `show` uses `upvar`), or, at the top level, the same variable spelled `::x`.
- Skipped when the variable may be written before the branch reads it. The write can be earlier in the branch, in a nested branch, or in a command substitution in the `if` condition or `switch` subject (`switch -- [incr x] …`). It can also be anywhere inside an earlier command of the branch: a `while` or `foreach` body or condition, a `catch` or `try` script, handler or result variable, a bare `expr {[incr x]}`, or an inner `switch` arm. The moved copy would replace that write.
- Skipped when a variable that the assigned value reads may be written in a branch, including inside a command substitution: `set x $c` stays ahead of `if {$c} {set y [incr c]; puts $x}`.
- Skipped when a command the analyser cannot see (one defined in a sourced file, say) may run after the assignment and before the moved copy, because it could read the variable through `uplevel`, or when a trace such a command added would print the stored value.
- Skipped in a procedure, or at the top level, when a command substitution there runs a renamed or aliased command (`[plus n]` after `rename incr plus`), because that command may read or write the variable.

## How to disable

Toggle the optimiser profile in your editor settings. See the [optimiser feature](../features/kcs-feature-optimiser.md) for profile options.

## Related

- [KCS codes index](README.md)
- [Optimiser feature](../features/kcs-feature-optimiser.md)
- [Code sinking](../../GLOSSARY.md#lcp)
- Related codes: `O126`, `O127`
