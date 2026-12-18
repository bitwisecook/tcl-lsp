package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint no 0
test t1 {d} -constraints no -body {set x 1}
test t2 {d} -body {puts $x}
