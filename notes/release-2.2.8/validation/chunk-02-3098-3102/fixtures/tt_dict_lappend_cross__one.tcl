package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {dict lappend d a 1}
test t2 {d} -body {puts $d}
