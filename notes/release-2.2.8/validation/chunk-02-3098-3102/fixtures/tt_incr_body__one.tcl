package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set n 0; incr n}
test t2 {d} -body {puts $n}
