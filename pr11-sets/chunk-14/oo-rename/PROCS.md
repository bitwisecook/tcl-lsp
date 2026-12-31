# Rename of procedures, namespaces and variables: independent test

Build: `claude/project-thread-04urmf` at 428a81b8ec (pull request 7, with 5's cd1e0e6692 and an earlier head of 6).

`procgen.py SERVER VERSION[,VERSION] [REGEX]` makes 2,476 programs, renames each name from each place it stands in, runs the program in tclsh before and after, and compares the output. It tries a free new name and one that is taken. `prockinds.py FILE...` groups the output. It needs `renlib.py` beside it; `PROBE` is the folder of `tcl_probe.py`, `J` the number of processes.

| | ok | changes the output | refused | no edit and no message |
|---|---|---|---|---|
| Tcl 8.6 | 3,192 | 764 | 1,810 | 3,487 |
| Tcl 9.0 and 9.1 (before 10 more renames were added) | 3,143 | 747 | 1,809 | 3,362 |
| v2.2.7, Tcl 8.6 | 2,942 | 1,168 | 1,582 | 3,577 |

All 13 causes are in v2.2.7 too. Three kinds of program show a fault now and none there: a procedure defined in both branches of `if`, and `namespace upvar` or `array set` with a variable that `set box::cnt 3` made. v2.2.7 fails on simpler forms of the first two: it misses one of the two definitions in `if`, and it changes `$c` as well.

One rename is counted for each place that gives different edits. Right is an edit that keeps the output, or a refusal. Names built at run time (`rt.*`) are counted apart as RUNTIME. Counts below are for 8.6.

## A. Two files: the variable of the other file (73)

A rename that starts in the file without the assignment edits only that file, and one that starts in a procedure of a namespace edits only its own file. A rename that starts at `set val 3` is refused or right.

```tcl
--- lib.tcl
set val 3
--- main.tcl
source [file join [file dirname [info script]] lib.tcl]
proc f {} {
 global val
 puts $val
}
f
```

## B. Two files: started at the word in `namespace export` (96)

Started at `proc get`, the rename is right. Started at `export get`, it misses the other file.

```tcl
--- lib.tcl
namespace eval box {
 proc get {} {return 3}
 namespace export get
}
--- main.tcl
source [file join [file dirname [info script]] lib.tcl]
puts [box::get]
```

## C. The name in a word that runs later (346)

`eval {work a}`, `eval [list work a]`, `after`, `trace`, `lsort -command`, `interp alias`, `set c {work a}; eval $c` are right. These aren't edited or refused:

```tcl
proc work {args} {puts "w $args"}
eval "work a"
{*}[list work a]
foreach c {{work a} {work b}} {eval $c}
proc c {f} {{*}$f a}
c {work}
proc d {{f work}} {{*}$f a}
d
lappend q {work a}
foreach c $q {eval $c}
puts [subst {[work a]}]
```

With an imported procedure, `set c [list work a]; {*}$c` is missed too.

## D. The name is only data (57)

```tcl
namespace eval box {variable cnt 3; proc get {} {return 3}}
set n box
puts [${n}::get]
puts [info procs box::*]
```

```tcl
proc f {} {
 set val 3
 set n val
 puts [set $n]
 puts [llength [info vars val]]
}
f
```

At the top level the same variable is refused.

## E. The new name is taken (79)

After `rename old work`, a rename of `old` to `work`. Also `work` to `c` where the namespace path finds `work`, `cnt` to `box::a` where another command creates `a`, and a parameter `val` to the name of the next parameter with a default value.

```tcl
proc old {args} {puts "w $args"}
rename old work
work a
```

```tcl
proc f {val {other 1}} {
 puts $other$val
}
f 3
```

## F. A variable reached by `upvar`, `uplevel` or `eval "..."` (61)

```tcl
proc inc {n} {upvar 1 $n x; incr x}
set val 3
inc val
puts $val
```

```tcl
set val 3
eval "set val 4"
puts $val
```

```tcl
set val 3
upvar 0 val alias
incr alias
puts $val
```

## G, H. Ensembles (23)

A subcommand after `interp alias`, `coroutine`, `tailcall` or `trace` isn't edited. A rename of the namespace misses the ensemble command, which has the same name.

```tcl
namespace eval n {proc work {args} {puts "w $args"}; namespace export work; namespace ensemble create}
interp alias {} go {} n work a
go
n work b
```

## I. `dict with` (5)

Started at `val` after `dict with`, the rename changes `$k`, which the dictionary creates. The answer varies: of 12 runs of one program, 7 gave this edit and 5 gave none. So the order of a hash table decides, and that needs a repair of its own.

```tcl
proc f {val} {
 set val {k 1}; dict with val {puts $k}
}
f 3
```

## J. `namespace eval q {set val 8}` (9)

In Tcl 8 this sets the global `val`, if `q` has no `val`.

```tcl
set val 3
namespace eval q {set val 8}
puts $val
```

## K, L, M. Other ways to reach a member of a namespace (15)

`namespace code get` isn't edited. After `namespace upvar box cnt c`, the rename of `cnt` also changes `$c`. `global box::cnt` misses `box`, and in two files `variable ::box::cnt` misses both.

```tcl
namespace eval box {variable cnt 3; proc get {} {variable cnt; return $cnt}}
set c [namespace eval box {namespace code get}]
puts [eval $c]
```

```tcl
namespace eval box {variable cnt 3; proc get {} {variable cnt; return $cnt}}
namespace upvar box cnt c
puts $c
```

```tcl
namespace eval box {variable cnt 3; proc get {} {variable cnt; return $cnt}}
proc f {} {global box::cnt; puts $cnt}
f
```
