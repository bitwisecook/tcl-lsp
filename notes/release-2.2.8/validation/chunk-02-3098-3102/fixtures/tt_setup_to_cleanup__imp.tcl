package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {set x 1} -body {} -cleanup {puts $x}
