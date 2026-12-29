# KCS: O122 — Convert tail-recursive proc to iterative while loop

> **Audience:** User
> **Type:** Optimisation

## Applies to

all-editors, optimisation, tail-call

## Profiles

full

## Question

What does O122 rewrite, and when does it fire?

## Why

An iterative loop has zero call overhead and cannot overflow the stack regardless of input size. This fires when a fully tail-recursive proc can be expressed as a `while` loop.

## Before

```tcl
proc fact {n} {
    if {$n <= 1} { return 1 } else { fact [expr {$n - 1}] }
}
```

## After

```tcl
proc fact {n} {while {1} {
    if {$n <= 1} { return 1 } else { set n [expr {$n - 1}] }
}}
```

The recursive call becomes a reassignment of the parameters, and the body is
wrapped in `while {1}`, opened on the `proc` line; the existing `return`s are
what leave the loop. A proc with several parameters reassigns them together
with `lassign`. The rest of the body is kept byte for byte, its indentation
too: a line break inside a braced or quoted word is part of that word's value,
so indenting the line after it would change the value.

## Safety conditions

- Skipped when any self-call is **not** in [tail position](../../GLOSSARY.md#tail-position), including one in an `if` / `while` / `for` condition or a `switch` subject — the loop body would still evaluate that call recursively.
- That holds however the non-tail call is spelled, including in a statement that keeps no argument words of its own: a fused `set acc [expr {$acc + [f $n]}]`, a bare `expr {[f $n]}`, or `incr acc [f $n]`, and wherever the call sits in its bracket script: after a line break (`[` at the end of a line), after another command (`[set y 0; f $n]`), inside a quoted word (`"{[f 0]}"`) or in a body nested in the substitution (`[if {$n} {list [f 0]}]`). A mention of the name where a command could start counts too, which only refuses the conversion.
- Skipped when the proc's name may mean another command by the time the call runs: the file defines it twice, renames or aliases it, gives it to a coroutine or a child interpreter, or defines, renames or aliases a command whose name is computed (`proc [namespace current]::f …`). A proc that replaces itself and then calls itself reaches the new definition, and the loop would never end.
- Skipped when a recursive call passes a different number of arguments than the proc declares. A bracketed argument such as `[expr {$n - 1}]` is one argument.
- Skipped when a recursive call expands its arguments with `{*}`, whose word count is not known until runtime.
- Skipped on Tcl 8.4 for a proc with more than one parameter, which has no `lassign` to reassign them.
- Skipped when the proc calls a command that neither the registry nor the file describes, such as an object or a proc from another file: it may look at its caller's frame, which one loop does not give each call.
- Skipped when no `return` ends the recursion. Tcl stops such a proc with an error; the loop would never end.

A recursion that is deeper than `interp recursionlimit` fails in Tcl and succeeds as a loop.

## How to disable

Toggle the optimiser profile in your editor settings. See the [optimiser feature](../features/kcs-feature-optimiser.md) for profile options.

## Related

- [KCS codes index](README.md)
- [Optimiser feature](../features/kcs-feature-optimiser.md)
- [Tail-call analysis](../../GLOSSARY.md#tail-call-optimisation)
- Related codes: `O121`, `O123`
