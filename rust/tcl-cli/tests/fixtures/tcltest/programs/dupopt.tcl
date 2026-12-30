package require tcltest
namespace import ::tcltest::*
test a b -body {set x 1} -body {set x 2} -result 2
