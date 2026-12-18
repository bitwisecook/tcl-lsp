package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {upvar 0 arr a; set a(1) 1}
test t2 {d} -body {puts $arr(1)}
