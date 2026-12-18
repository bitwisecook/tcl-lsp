package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1} -result 1
test t2 {d} -body {puts $x}
