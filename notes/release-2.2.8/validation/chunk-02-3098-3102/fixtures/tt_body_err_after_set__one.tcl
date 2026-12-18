package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1; error boom} -returnCodes error -result boom
test t2 {d} -body {puts $x}
