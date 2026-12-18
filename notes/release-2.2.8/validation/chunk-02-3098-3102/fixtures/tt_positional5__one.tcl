package require tcltest
namespace import ::tcltest::test
test t1 d {} {set x 1} 1
test t2 d {} {puts $x} {}
