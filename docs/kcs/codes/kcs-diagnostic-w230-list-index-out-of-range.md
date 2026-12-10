# KCS: W230 — Why does the analyser warn about a list index that is out of range?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, const-fold

## Profiles

default

## Question

Why does the analyser flag a constant index passed to `lindex`,
`lrange`, or `lreplace` that falls outside the list?

## Why

These commands silently return the empty string, clamp the range, or
(for `lreplace`) prepend/append instead of replacing when the index is
out of bounds. That silent behaviour hides real bugs: the programmer
usually expected an element and will never see the error. `linsert` is
deliberately excluded — its clamp always produces a sensible result, so
flagging it would second-guess intent.

The analyser checks two shapes. The first is a constant index into a list
whose elements it can count:

- A plain integer like `-1` or `5`.
- An `end-N` expression where `N` is larger than the list length minus
  one (so the resolved offset is negative).

The list can be written in the same command, as a literal or as a
command the analyser evaluates: `lindex [list a b c] 9` and
`lindex [split a,b,c ,] 9` are flagged. It can also be held in a
variable whose value the analyser knows at that command: one set from a
literal list, `[list …]`, `[split …]` or one of the builders below, or
built up with `lappend`. So
`lindex $xs 5` is flagged after `set xs {a b c}`. The command can stand on
its own line or sit inside another command, as in `puts [lindex $xs 5]`.
An index held in a variable whose value the analyser knows counts as a
constant, a loop's counter after the loop among them, wherever the
command sits, inside a quoted word too: `puts "<[lindex $xs $i]>"`.
A slice that starts past the end, as in `lrange $xs 3 end`, is empty
whatever its last index is.

A list built by `lrange`, `lreverse`, `lrepeat`, `concat` or `join` is
counted as each release builds it. A list returned by a command the
analyser does not evaluate, such as `lsort`, cannot be counted, so an
index into it is not checked. Nor is one from a command the file defines
itself. After `proc list …` anywhere in the file, `[list a b c]` may not be
Tcl's `list`, so `lindex [list a b c] 9` is not checked.

The second is an `lindex` whose index is a variable, into a list whose length
the analyser knows — a variable set from a literal list or from `[list …]` —
where every value the index may hold lies outside the list. A loop's counter
holds a known value after the loop when the analyser runs the loop to its
end:

```tcl
set xs {a b c}
for {set i 0} {$i < 5} {incr i} {}
puts [lindex $xs $i]   ;# i is 5 after the loop
```

The second shape is read for `lindex` alone, and not inside a quoted word;
there the first shape reads a counter whose value after the loop is known.

Each access is reported once. When both shapes apply to a variable index,
the second shape reports it.

## Example that triggers it

```tcl
set first [lindex {a b c} -1]    ;# want end, got ""
set tail  [lindex {a b c} end-5] ;# list only has 3 elements -> ""
set slice [lrange {a b c} 10 20]
set rest  [lrange {a b c} 3 end]  ;# starts past the end -> ""
set ninth [lindex [list a b c] 9] ;# list only has 3 elements -> ""
```

The analyser reports **`W230`** with the resolved offset and the list
length so the mistake is obvious.

## Fix

Use `end` for the last element, positive indices inside the range, or
`llength` to guard the access.

```tcl
set first [lindex {a b c} 0]
set last  [lindex {a b c} end]
```

## How to suppress

Add `# noqa: W230` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [W231 — `lset` index out of range](kcs-diagnostic-w231-lset-index-out-of-range.md)
- [W232 — string index out of range](kcs-diagnostic-w232-string-index-out-of-range.md)
