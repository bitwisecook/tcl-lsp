package require tcltest
namespace import ::tcltest::*
test a b -constraints {$nosuch > 1} -body {set x 1} -result 1
