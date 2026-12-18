package require tcltest
namespace import ::tcltest::*
set x 1
set b {puts $x}
test t1 {d} -body $b
