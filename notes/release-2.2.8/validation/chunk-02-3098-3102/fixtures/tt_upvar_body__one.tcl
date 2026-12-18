package require tcltest
namespace import ::tcltest::test
set g 1
test t1 {d} -body {upvar 0 g y; puts $y}
