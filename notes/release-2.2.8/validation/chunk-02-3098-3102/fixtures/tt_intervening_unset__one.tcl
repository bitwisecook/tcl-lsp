package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1}
unset x
test t2 {d} -body {puts $x}
