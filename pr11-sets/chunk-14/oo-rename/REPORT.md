# Rename in TclOO programs: independent test for #3617 (pull request 8)

Build: `claude/chunk-03-3406-wip` at 4ce9b58d with `pr7-part1-on-4ce9b58d.patch` and `pr8-parts2-5-on-part1.patch`. The work on classes across files is not in it, so read the 271 faults with two files only once it is.

`oogen.py SERVER VERSION[,VERSION] [REGEX]` makes 2,276 small programs, asks the server to rename each name from each place it stands in, and runs the program before and after in tclsh. It tries a free new name, a name that is taken, and for methods one that starts with a capital letter. `kinds.py FILE...` groups the output. `PROBE` sets the folder with `tcl_probe.py`, `J` the number of processes. The whole set takes about 3 minutes for each dialect.

| | ok | breaks | refused | no edit and no message |
|---|---|---|---|---|
| Tcl 8.6, 2,171 programs | 2,650 | 2,653 | 3,859 | 3,014 |
| Tcl 9.0 and 9.1, the 63 programs that need 9.0 | 90 | 45 | 624 | 54 |

An earlier run of all programs on 9.0 and 9.1 gave the same kinds. One rename is counted for each place that gives different edits. Right is an edit that keeps the output, or a refusal.

## A. The new name hides or shows the method (1,270)

Tcl exports a method only if its name starts with a lower-case letter. Renaming `work` to `Zfresh` edits every place, and then `$o Zfresh` is an unknown method. Refuse it where the method is called from outside, or add `export`.

```tcl
oo::class create C {method work {} {puts w}}
set o [C new]
$o work
```

## B. The new name is taken (562)

Method to method in one class or its superclass, class to class, instance variable to instance variable. With `work` renamed to `go` here, the second definition replaces the first, or a method calls itself for ever.

```tcl
oo::class create C {method work {} {puts w}; method go {} {my work}}
[C new] go
```

## C. `oo::objdefine` defines the method again on the object (58)

Renaming from either place edits only one, and `next` fails.

```tcl
oo::class create C {method work {} {puts w}}
C create obj
oo::objdefine obj {method work {} {puts ob; next}}
obj work
```

## D. `oo::objdefine obj forward` (31)

`oo::define C forward go my work` is right, this isn't.

```tcl
oo::class create C {method work {} {puts w}}
C create obj
oo::objdefine obj forward go2 my work
obj go2
```

## E. `my work` where only a subclass or the class with the mixin defines it (130)

The call in `A` stays `my work`. With two subclasses that both define it, a rename from one must edit the other too, or be refused.

```tcl
oo::class create A {method go {} {my work}}
oo::class create C {superclass A; method work {} {puts w}}
[C new] go
```

## F. After `deletemethod` (33)

A rename from `A` edits the word after `deletemethod` but not the definition in `C`.

```tcl
oo::class create A {method work {} {puts a}}
oo::class create C {superclass A; method work {} {puts c}}
oo::define C deletemethod work
[C new] work
```

## G. Object and method in a list (108)

`eval [list $o work]` and `after 0 [list $o work]` are right. These aren't:

```tcl
oo::class create C {method work {} {puts w}}
set o [C new]
{*}[list $o work]
set cmd [list $o work]; {*}$cmd
interp alias {} go {} $o work; go
trace add variable tv write [list apply {{o args} {$o work}} $o]; set tv 1
```

## K. `my $m` in a method of one object (15)

In a class this is refused, in `oo::objdefine` it isn't. The same goes for `[namespace which my] Help`, `[self namespace]::my Help`, `eval my Help` and others.

```tcl
oo::object create obj
oo::objdefine obj {
    method Help {} {puts h}
    method go {} {set m Help; my $m}
}
obj go
```

## L. A method that a later `oo::define` adds uses the instance variable (47)

A rename from the class misses `go`. If the variable is declared with `oo::define C variable cnt`, a rename from `go` edits only `go` (`v.late2.*`).

```tcl
oo::class create C {variable cnt; constructor {} {set cnt 3}}
oo::define C method go {} {puts $cnt}
[C new] go
```

## M, N. `my eval` and `[self namespace]::cnt` (32)

```tcl
oo::class create C {
    variable cnt
    constructor {} {set cnt 3}
    method a {} {my eval {puts $cnt}}
    method b {} {puts [set [self namespace]::cnt]}
}
set o [C new]; $o a; $o b
```

Variables of one object (`oo::objdefine obj {variable cnt; …}`) also miss `[my varname cnt]` (3).

## R, S, U. Three small ones (8)

`namespace import n::Kid` isn't edited; `info object isa class Kid` isn't edited; a `classmethod` called on an instance (`[C new] work`, Tcl 9) is renamed alone.

## H, I, J, O, P, Q, T. The name is only data (130)

`eval "$o work"` (27), a comparison with `[info object methods $o -all]` (25), a class made by a procedure or a method made by a loop (10), `set n cnt; set $n` and `info vars cnt` (24), `my up cnt` with `upvar` (8), `foreach c {Base Kid} {$c new}` and `mk Kid` (30), `set p -work; $o configure $p` (6). The same word stands in the program as a whole word, unlike its other uses, so a refusal or a warning is possible. `$o $m` is already refused. If you leave some as limits, please say which, and the set can leave them out.
