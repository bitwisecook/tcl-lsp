package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set x 1} -cleanup {puts $x}
