package require tcltest
namespace import ::tcltest::*
test a b -body {set x 1} -result 1
test a c -body {set x 2} -result 2
