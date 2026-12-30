package require tcltest
namespace import ::tcltest::*
test a b -match globb -body {set x 1} -result 1
