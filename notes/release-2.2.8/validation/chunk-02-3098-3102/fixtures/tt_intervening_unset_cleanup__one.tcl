package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1}
test t2 {d} -body {} -cleanup {unset x}
test t3 {d} -body {puts $x}
