package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set a(1) 1; set a(2) 2}
test t2 {d} -body {unset a(2)}
test t3 {d} -body {puts $a(1)}
