package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {upvar 0 g y; puts $y}
