package require tcltest
namespace import ::tcltest::*
test a b -constraints {unix && } -body {set x 1} -result 1
