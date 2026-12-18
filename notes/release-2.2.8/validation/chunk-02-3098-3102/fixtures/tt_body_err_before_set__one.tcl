package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {error boom; set x 1} -returnCodes error -result boom
test t2 {d} -body {puts $x}
