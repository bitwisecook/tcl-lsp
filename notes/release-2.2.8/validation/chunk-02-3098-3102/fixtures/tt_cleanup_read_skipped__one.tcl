package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint no 0
test t1 {d} -constraints no -setup {set x 1} -body {} -cleanup {puts $x}
test t2 {d} -body {puts $x}
