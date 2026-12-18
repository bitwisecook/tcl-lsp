package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {dict set d a 1}
test t2 {d} -body {puts [dict get $d a]}
