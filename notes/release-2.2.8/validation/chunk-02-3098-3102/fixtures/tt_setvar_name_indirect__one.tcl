package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set n x; set $n 1}
test t2 {d} -body {puts $x}
