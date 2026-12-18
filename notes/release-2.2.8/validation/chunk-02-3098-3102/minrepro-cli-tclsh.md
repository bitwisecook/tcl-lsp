# Minimal repros: CLI W210 positions are 1-based line:col; tclsh = pinned shells

## C1_issue3098_shape1
```tcl
package require tcltest
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
Make new
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@5:6 | - | - | rc=0 ok |
| tcl8.5 | absent@5:6 | - | - | rc=0 ok |
| tcl8.6 | absent@5:6 | - | - | rc=0 ok |
| tcl9.0 | absent@5:6 | - | - | rc=0 ok |
| tcl9.1 | absent@5:6 | - | - | rc=0 ok |

## C2_issue3102_foreach
```tcl
package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test t$i {d} -body {}
}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | i@4:11 | i@4:11 | - | rc=0 ok |
| tcl8.5 | i@4:11 | i@4:11 | - | rc=0 ok |
| tcl8.6 | i@4:11 | i@4:11 | - | rc=0 ok |
| tcl9.0 | i@4:11 | i@4:11 | - | rc=0 ok |
| tcl9.1 | i@4:11 | i@4:11 | - | rc=0 ok |

## C3_issue3103
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set x 1} -result 1
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | x@4:25 | x@4:25 | - | rc=0 ok |
| tcl8.5 | x@4:25 | x@4:25 | - | rc=0 ok |
| tcl8.6 | x@4:25 | x@4:25 | - | rc=0 ok |
| tcl9.0 | x@4:25 | x@4:25 | - | rc=0 ok |
| tcl9.1 | x@4:25 | x@4:25 | - | rc=0 ok |

## C4_issue3104
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m; puts $m}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | m@3:41 | m@3:41 | - | rc=0 ok |
| tcl8.5 | m@3:41 | m@3:41 | - | rc=0 ok |
| tcl8.6 | m@3:41 | m@3:41 | - | rc=0 ok |
| tcl9.0 | m@3:41 | m@3:41 | - | rc=0 ok |
| tcl9.1 | m@3:41 | m@3:41 | - | rc=0 ok |

## C5_issue3105
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {puts $x}
set x 1
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | x@3:25 | rc=0 can't read "x": no such variable |
| tcl8.5 | - | - | x@3:25 | rc=0 can't read "x": no such variable |
| tcl8.6 | - | - | x@3:25 | rc=0 can't read "x": no such variable |
| tcl9.0 | - | - | x@3:25 | rc=0 can't read "x": no such variable |
| tcl9.1 | - | - | x@3:25 | rc=0 can't read "x": no such variable |

## M1_3102_second_test_eager_name
```tcl
package require tcltest
namespace import ::tcltest::*
set i 1
test t1 {d} -body {}
test u$i {d} -body {}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | i@5:7 | i@5:7 | i@5:7 | rc=0 ok |
| tcl8.5 | i@5:7 | i@5:7 | i@5:7 | rc=0 ok |
| tcl8.6 | i@5:7 | i@5:7 | i@5:7 | rc=0 ok |
| tcl9.0 | i@5:7 | i@5:7 | i@5:7 | rc=0 ok |
| tcl9.1 | i@5:7 | i@5:7 | i@5:7 | rc=0 ok |

## M2_3102_foreach_two_tests
```tcl
package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test a-$i {d} -body {}
    test b-$i {d} -body {}
}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | i@4:12 | i@4:12 | i@5:12 | rc=0 ok |
| tcl8.5 | i@4:12 | i@4:12 | i@5:12 | rc=0 ok |
| tcl8.6 | i@4:12 | i@4:12 | i@5:12 | rc=0 ok |
| tcl9.0 | i@4:12 | i@4:12 | i@5:12 | rc=0 ok |
| tcl9.1 | i@4:12 | i@4:12 | i@5:12 | rc=0 ok |

## M3_3102_second_test_eager_desc
```tcl
package require tcltest
namespace import ::tcltest::*
set i 1
test t1 {d} -body {}
test u1 "d $i" -body {}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | i@5:12 | i@5:12 | i@5:12 | rc=0 ok |
| tcl8.5 | i@5:12 | i@5:12 | i@5:12 | rc=0 ok |
| tcl8.6 | i@5:12 | i@5:12 | i@5:12 | rc=0 ok |
| tcl9.0 | i@5:12 | i@5:12 | i@5:12 | rc=0 ok |
| tcl9.1 | i@5:12 | i@5:12 | i@5:12 | rc=0 ok |

## M4_3103_lsp_proc_cross_test
```tcl
package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {set x 1}
    test t2 {d} -body {puts $x}
}
run
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | x@5:29 | x@5:29 | - | rc=0 ok |
| tcl8.5 | x@5:29 | x@5:29 | - | rc=0 ok |
| tcl8.6 | x@5:29 | x@5:29 | - | rc=0 ok |
| tcl9.0 | x@5:29 | x@5:29 | - | rc=0 ok |
| tcl9.1 | x@5:29 | x@5:29 | - | rc=0 ok |

## M5_3102_second_test_qualified
```tcl
package require tcltest
set i 1
::tcltest::test t1 {d} -body {}
::tcltest::test u$i {d} -body {}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | i@4:18 | i@4:18 | i@4:18 | rc=0 ok |
| tcl8.5 | i@4:18 | i@4:18 | i@4:18 | rc=0 ok |
| tcl8.6 | i@4:18 | i@4:18 | i@4:18 | rc=0 ok |
| tcl9.0 | i@4:18 | i@4:18 | i@4:18 | rc=0 ok |
| tcl9.1 | i@4:18 | i@4:18 | i@4:18 | rc=0 ok |

## N1_3112_cmdsetloc_top
```tcl
proc Make {} {set c set; $c absent 1}
Make
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |

## N1p_3112_cmdsetloc_pkg
```tcl
package require tcltest
proc Make {} {set c set; $c absent 1}
Make
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@4:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | absent@4:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | absent@4:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | absent@4:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | absent@4:6 | - | - | rc=1 can't read "absent": no such variable |

## N2_3112_evalargs_local
```tcl
proc Run {args} {eval $args}
Run set absent 1
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | absent@3:6 | - | - | rc=1 can't read "absent": no such variable |

## N3_3112_uplevel_computed_frame
```tcl
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
proc run {} {Make}
run
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@5:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | absent@5:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | absent@5:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | absent@5:6 | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | absent@5:6 | - | - | rc=1 can't read "absent": no such variable |

## N4_3113_regexp_elem_other
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m(1); puts $m(2)}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | m(2)@3:44 | m(2)@3:44 | - | rc=0 can't read "m(2)": no such element in array |
| tcl8.5 | m(2)@3:44 | m(2)@3:44 | - | rc=0 can't read "m(2)": no such element in array |
| tcl8.6 | m(2)@3:44 | m(2)@3:44 | - | rc=0 can't read "m(2)": no such element in array |
| tcl9.0 | m(2)@3:44 | m(2)@3:44 | - | rc=0 can't read "m(2)": no such element in array |
| tcl9.1 | m(2)@3:44 | m(2)@3:44 | - | rc=0 can't read "m(2)": no such element in array |

## N4b_3113_regexp_elem_whole
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m(1); puts $m}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | m@3:44 | m@3:44 | - | rc=0 can't read "m": variable is array |
| tcl8.5 | m@3:44 | m@3:44 | - | rc=0 can't read "m": variable is array |
| tcl8.6 | m@3:44 | m@3:44 | - | rc=0 can't read "m": variable is array |
| tcl9.0 | m@3:44 | m@3:44 | - | rc=0 can't read "m": variable is array |
| tcl9.1 | m@3:44 | m@3:44 | - | rc=0 can't read "m": variable is array |

## N5_3113_computed_constraint
```tcl
package require tcltest
::tcltest::testConstraint hasx [info exists x]
::tcltest::test t1 {d} -constraints hasx -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | x@3:54 | rc=0 ok |
| tcl8.5 | - | - | x@3:54 | rc=0 ok |
| tcl8.6 | - | - | x@3:54 | rc=0 ok |
| tcl9.0 | - | - | x@3:54 | rc=0 ok |
| tcl9.1 | - | - | x@3:54 | rc=0 ok |

## O1_readfirst_global_setter
```tcl
proc Make {} {global absent; set absent 1}
puts $absent
Make
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | - | - | - | rc=1 can't read "absent": no such variable |

## O2_upvar_alias_write
```tcl
upvar #0 g y
set y 1
puts $g
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | g@3:6 | g@3:6 | g@3:6 | rc=0 ok |
| tcl8.5 | g@3:6 | g@3:6 | g@3:6 | rc=0 ok |
| tcl8.6 | g@3:6 | g@3:6 | g@3:6 | rc=0 ok |
| tcl9.0 | g@3:6 | g@3:6 | g@3:6 | rc=0 ok |
| tcl9.1 | g@3:6 | g@3:6 | g@3:6 | rc=0 ok |

## O3_three_chain_block
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set x 1}
if {[llength $::argv] > 5} {puts hi}
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | x@5:25 | x@5:25 | x@5:25 | rc=0 ok |
| tcl8.5 | x@5:25 | x@5:25 | x@5:25 | rc=0 ok |
| tcl8.6 | x@5:25 | x@5:25 | x@5:25 | rc=0 ok |
| tcl9.0 | x@5:25 | x@5:25 | x@5:25 | rc=0 ok |
| tcl9.1 | x@5:25 | x@5:25 | x@5:25 | rc=0 ok |

## O4_user_defined_test_proc
```tcl
proc test {n d args} {}
test t1 d -body {set x 1}
test t2 d -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | x@3:1 | x@3:1 | x@3:1 | rc=0 ok |
| tcl8.5 | x@3:1 | x@3:1 | x@3:1 | rc=0 ok |
| tcl8.6 | x@3:1 | x@3:1 | x@3:1 | rc=0 ok |
| tcl9.0 | x@3:1 | x@3:1 | x@3:1 | rc=0 ok |
| tcl9.1 | x@3:1 | x@3:1 | x@3:1 | rc=0 ok |

## X1_catch_setter
```tcl
proc Make {} {uplevel 1 {set absent 1}}
catch {Make}
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl8.5 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl8.6 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl9.0 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl9.1 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |

## X1b_if_computed_setter
```tcl
package require tcltest
proc Make {} {eval "set ::absent 1"}
if {1} {Make}
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl8.5 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl8.6 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl9.0 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl9.1 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |

## X1c_foreach_computed_head
```tcl
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
foreach i {1 2} {Make}
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl8.5 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl8.6 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl9.0 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |
| tcl9.1 | absent@4:6 | absent@4:6 | absent@4:6 | rc=0 ok |

## X2_apply_setter
```tcl
proc Make {} {apply {{} {set ::absent 1}}}
Make
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | absent@3:6 | absent@3:6 | absent@3:6 | rc=1     (file "/home/user/audit/notes/release-2.2.8/validation/chunk-02-3098-3102/mi |
| tcl8.5 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl8.6 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl9.0 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |
| tcl9.1 | absent@3:6 | absent@3:6 | absent@3:6 | rc=0 ok |

## X3_redefined_setter
```tcl
proc Make {} {uplevel 1 {set absent 1}}
proc Make {} {}
Make
puts $absent
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl8.5 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl8.6 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl9.0 | - | - | - | rc=1 can't read "absent": no such variable |
| tcl9.1 | - | - | - | rc=1 can't read "absent": no such variable |

## X4_globimport_testConstraint
```tcl
package require tcltest
namespace import ::tcltest::*
testConstraint no 0
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.5 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.6 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.0 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.1 | - | - | - | rc=0 can't read "x": no such variable |

## X4b_globimport_cleanupTests
```tcl
package require tcltest
namespace import ::tcltest::*
cleanupTests
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.5 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.6 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.0 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.1 | - | - | - | rc=0 can't read "x": no such variable |

## X4c_constraint_skip_glob_vs_qual
```tcl
package require tcltest
namespace import ::tcltest::*
testConstraint no 0
test t1 {d} -constraints no -body {set x 1}
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.5 | - | - | - | rc=0 can't read "x": no such variable |
| tcl8.6 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.0 | - | - | - | rc=0 can't read "x": no such variable |
| tcl9.1 | - | - | - | rc=0 can't read "x": no such variable |

## X5_makefile_setup_cleanup
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {set f [makeFile hello f.txt]} -body {} -cleanup {puts $f}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | f@3:75 | f@3:75 | f@3:75 | rc=0 ok |
| tcl8.5 | f@3:75 | f@3:75 | f@3:75 | rc=0 ok |
| tcl8.6 | f@3:75 | f@3:75 | f@3:75 | rc=0 ok |
| tcl9.0 | f@3:75 | f@3:75 | f@3:75 | rc=0 ok |
| tcl9.1 | f@3:75 | f@3:75 | f@3:75 | rc=0 ok |

## X6_array_dynamic_index
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set a(1) 1}
test t2 {d} -body {set k 1; puts $a($k)}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | a@4:34 | a@4:34 | a@4:34 | rc=0 ok |
| tcl8.5 | a@4:34 | a@4:34 | a@4:34 | rc=0 ok |
| tcl8.6 | a@4:34 | a@4:34 | a@4:34 | rc=0 ok |
| tcl9.0 | a@4:34 | a@4:34 | a@4:34 | rc=0 ok |
| tcl9.1 | a@4:34 | a@4:34 | a@4:34 | rc=0 ok |

## X7_name_collision
```tcl
package require tcltest
namespace import ::tcltest::*
test t2 {d} -body {puts $t2}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=0 can't read "t2": no such variable |
| tcl8.5 | - | - | - | rc=0 can't read "t2": no such variable |
| tcl8.6 | - | - | - | rc=0 can't read "t2": no such variable |
| tcl9.0 | - | - | - | rc=0 can't read "t2": no such variable |
| tcl9.1 | - | - | - | rc=0 can't read "t2": no such variable |

## X7b_desc_collision
```tcl
package require tcltest
namespace import ::tcltest::*
test t2 {d} -body {puts $d}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | - | - | - | rc=0 can't read "d": no such variable |
| tcl8.5 | - | - | - | rc=0 can't read "d": no such variable |
| tcl8.6 | - | - | - | rc=0 can't read "d": no such variable |
| tcl9.0 | - | - | - | rc=0 can't read "d": no such variable |
| tcl9.1 | - | - | - | rc=0 can't read "d": no such variable |

## X8_catch_cross_test
```tcl
package require tcltest
namespace import ::tcltest::*
catch {test t1 {d} -body {set x 1}}
test t2 {d} -body {puts $x}
```
| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |
|---|---|---|---|---|
| tcl8.4 | x@4:25 | x@4:25 | x@4:25 | rc=0 ok |
| tcl8.5 | x@4:25 | x@4:25 | x@4:25 | rc=0 ok |
| tcl8.6 | x@4:25 | x@4:25 | x@4:25 | rc=0 ok |
| tcl9.0 | x@4:25 | x@4:25 | x@4:25 | rc=0 ok |
| tcl9.1 | x@4:25 | x@4:25 | x@4:25 | rc=0 ok |
