package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {lassign {1 2} p q}
test t2 {d} -body {puts $q}
