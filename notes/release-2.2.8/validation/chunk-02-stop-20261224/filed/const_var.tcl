package require tcltest
set on 0
if {$on} { tcltest::testConstraint c [info exists x] } else { tcltest::testConstraint c 1 }
tcltest::test a {} -constraints c -body { set x } -result 1
