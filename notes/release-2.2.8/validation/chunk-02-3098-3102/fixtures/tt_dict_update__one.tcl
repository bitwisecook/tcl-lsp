package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set d {a 1}; dict update d a v {}; puts $v}
