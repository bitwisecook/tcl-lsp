package require tcltest
namespace import ::tcltest::*
set x 1
test t1 {d} -body [list puts $x]
