package require tcltest
namespace import ::tcltest::*
test a b -body {test a.1 b -body {string length} -result 1; set x 1} -result 1
