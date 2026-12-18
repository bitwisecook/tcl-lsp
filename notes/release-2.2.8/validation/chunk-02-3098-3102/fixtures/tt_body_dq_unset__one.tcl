package require tcltest
namespace import ::tcltest::test
test t1 {d} -body "puts $x"
set x 1
