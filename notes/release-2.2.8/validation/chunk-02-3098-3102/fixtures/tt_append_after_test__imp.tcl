package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {puts $x}
append x 1
