package require tcltest
namespace import ::tcltest::test
set r 5
test t1 {d} -body {set x 5} -result $r
