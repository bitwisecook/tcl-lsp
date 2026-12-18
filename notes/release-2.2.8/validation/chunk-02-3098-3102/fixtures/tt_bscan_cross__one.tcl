package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {binary scan \x01 c n}
test t2 {d} -body {puts $n}
