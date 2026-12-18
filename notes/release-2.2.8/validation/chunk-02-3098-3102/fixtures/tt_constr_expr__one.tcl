package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint yes 1
::tcltest::testConstraint no 0
test t1 {d} -constraints {yes no} -body {set x 1}
test t2 {d} -body {puts $x}
