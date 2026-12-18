package require tcltest
namespace import ::tcltest::*
testConstraint yes 1
testConstraint no 0
test t1 {d} -constraints {yes no} -body {set x 1}
test t2 {d} -body {puts $x}
