package require tcltest
namespace import ::tcltest::test
set x 1
set b {puts $x}
test t1 {d} -body $b
