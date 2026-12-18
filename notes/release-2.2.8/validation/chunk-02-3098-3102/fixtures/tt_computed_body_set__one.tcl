package require tcltest
namespace import ::tcltest::test
set x 1
test t1 {d} -body [list puts $x]
