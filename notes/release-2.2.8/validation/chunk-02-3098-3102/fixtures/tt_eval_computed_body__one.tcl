package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set c set; $c x 1}
test t2 {d} -body {puts $x}
