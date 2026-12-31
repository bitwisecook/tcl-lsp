# Rename in tcltest files: independent test for pull request 10 (part E)

Build: `claude/2.2.8-08-test-symbols` at 828355f180. Not built with the other pull requests.

`testgen.py SERVER VERSION[,VERSION] [REGEX]` makes 3,693 test files, renames each name from each place it stands in, runs the tests before and after, and compares the whole output: passed, skipped and failed tests and the totals. It tries a free new name, a name that is taken, and `unix` for a constraint. `testkinds.py FILE...` groups the output. It needs `renlib.py` beside it; `PROBE` is the folder of `tcl_probe.py`, `J` the number of processes.

Each program comes in up to six layouts: one file (`one`), definitions in a sourced `lib.tcl` (`lib`), tests in a sourced `a.test` (`use`), both sourced (`both`), a test file that sources the helpers and runs under another one (`self`), and one file with the tests in a namespace (`nse`).

| | ok | changes the result | refused | no edit and no message |
|---|---|---|---|---|
| Tcl 8.6, all 3,693 files | 2,996 | 1,770 | 12,716 | 23,499 |
| Tcl 9.0 and 9.1, 1,294 files (layouts `one` and `self`) | 1,702 | 549 | 6,383 | 4,778 |

The faults on 9.0 and 9.1 are the same ones, place by place, as on 8.6 for those files. Counts below are for 8.6.

One rename is counted for each place that gives different edits. Right is an edit that keeps the result, or a refusal. Names built at run time (`rt.*`) are counted apart as RUNTIME.

## A. The cursor on `net` in `testConstraints(net)` (462)

The rename takes the array instead of the element: it edits `::tcltest::testConstraints` to `::tcltest::zfresh`. The tests that need `net` are then skipped without an error, or the read fails. The array belongs to tcltest, so a rename of it must be refused, and one of the element must go through the constraint.

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
set ::tcltest::testConstraints(net) 1
test a-1 d -constraints net -body {set x 1} -result 1
cleanupTests
```

## B. A sourced file without its own `package require tcltest` (770)

`main.tcl` loads tcltest and sources this file. The server doesn't know `test` and `customMatch` here, so procedures and variables in the scripts of a test, and the command given to `customMatch`, aren't edited. Constraints are right here.

```tcl
--- a.test
set val 1
test a-1 d -body {set val} -result 1
--- main.tcl
package require tcltest 2
namespace import -force ::tcltest::*
source [file join [file dirname [info script]] a.test]
cleanupTests
```

## C. The new name is another procedure (9)

`rm` renamed to `mk` isn't refused when a test defines or deletes `mk`.

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
proc mk {} {return 1}
proc rm {} {puts rm}
test a-1 d -body {mk} -cleanup {rename mk {}} -result 1
rm
cleanupTests
```

## D, E. A match mode, or its procedure, given to a wrapper (125)

The same wrapper with a constraint is refused.

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
proc cmp {want got} {expr {$got == $want}}
customMatch near cmp
proc t {n m b r} {test $n d -match $m -body $b -result $r}
t a-1 near {set x 1} 1
cleanupTests
```

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
proc cmp {want got} {expr {$got == $want}}
proc mode {n c} {customMatch $n $c}
mode near cmp
test a-1 d -match near -body {set x 1} -result 1
cleanupTests
```

## F. `configure -skip $no` (4)

After the rename the test runs that should be skipped.

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
set no a-1
configure -skip $no
test a-1 d {set x 1} 1
cleanupTests
```

## K. A variable in `-cleanup {unset val}` (8)

`-setup` and `-body` are edited, `-cleanup` isn't.

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
test a-1 d -setup {set val 1} -body {incr val} -cleanup {unset val} -result 2
cleanupTests
```

## L. A helper called in `-cleanup`, defined in another file (30)

Calls in `-setup` and `-body` are edited, and in one file `-cleanup` is too.

```tcl
--- lib.tcl
proc rm {} {puts rm}
--- main.tcl
package require tcltest 2
namespace import -force ::tcltest::*
source [file join [file dirname [info script]] lib.tcl]
test a-1 d -body {set v 1} -cleanup {rm} -result 1
cleanupTests
```

## J. A helper in a constraint expression (12)

```tcl
package require tcltest 2
namespace import -force ::tcltest::*
proc mk {} {return 1}
test a-1 d -constraints {[mk]} -body {set x 1} -result 1
cleanupTests
```

## G, H, I, M, N. Not only in tests (350)

These are faults of the rename of ordinary procedures and variables. I test that next on its own, so leave them until its result is there, unless you own that code.

- G: `namespace import h::*`, then `mk 1` (160).
- H: script text that reaches `test` through a wrapper, `foreach`, an option list, a variable or `makeFile`: `t a-1 {mk 1} 1`, `set b {mk 1}; test a-1 d -body $b -result 1` (140).
- I: `info commands mk`, and an expected result such as `{wrong # args: should be "mk ?n?"}` (37).
- M: `proc g {} {set ::val 3}` with `val` in a test (9).
- N: `info vars val` (4).
