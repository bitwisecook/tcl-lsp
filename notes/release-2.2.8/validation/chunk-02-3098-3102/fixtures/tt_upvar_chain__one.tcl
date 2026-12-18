package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {upvar 0 g y; upvar 0 y z; set z 1}
test t2 {d} -body {puts $g}
