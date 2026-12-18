package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set a(1) 1}
unset a
test t2 {d} -body {puts $a(1)}
