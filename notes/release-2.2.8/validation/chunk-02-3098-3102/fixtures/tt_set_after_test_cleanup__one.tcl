package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {} -cleanup {puts $x}
set x 1
