package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set a(1) 1}
test t2 {d} -body {array unset a}
test t3 {d} -body {puts $a(1)}
