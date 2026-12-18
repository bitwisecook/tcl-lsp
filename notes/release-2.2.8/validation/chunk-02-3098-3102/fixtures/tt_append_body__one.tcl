package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {append s a}
test t2 {d} -body {puts $s}
