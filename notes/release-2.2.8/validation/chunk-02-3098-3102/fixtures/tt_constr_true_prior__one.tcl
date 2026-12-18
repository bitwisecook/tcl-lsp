package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint yes 1
test t1 {d} -constraints yes -body {set x 1}
test t2 {d} -body {puts $x}
